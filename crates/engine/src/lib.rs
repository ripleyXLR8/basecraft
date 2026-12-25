//! BaseCraft data engine: an in-memory database loaded from a `.fmp12`
//! file, with FileMaker's record, found-set, find, sort and calculation
//! semantics.

mod access;
mod calc_styles;
pub mod charset;
mod dbf;
pub mod export;
mod external;
mod find;
pub mod format;
mod host;
pub mod import;
mod joins;
#[cfg(test)]
mod large_tests;
pub mod odbc;
pub mod replace;
mod stored;
pub mod summary;
mod tracked;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use calc::Value;
use fmp12::schema::{DataType, FieldKind};
use fmp12::schema_edit::{CustomFunctionSpec, EditError, Editor, FieldSpec, RelationshipSpec};
pub use fmstore::records::When;

/// Why [`Database::entered_text`] refuses an entry, with the example of the
/// form asked for (LAY-03 v1.12 §2.11.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Date(String),
    Timestamp(String),
}

pub use find::Scope as FindScope;
pub use find::{
    Found, Request, find, find_from, find_in, omit, quick_find, related_key, show_all,
    show_omitted, sort, sort_from,
};
pub use fmfind;
pub use fmp12::containers::Stored;
pub use fmp12::schema::{rep_key, split_rep_key};
pub use joins::JoinIndexes;
use joins::{joins, key_lines};
pub use stored::{FROM_FILE, Recalc};
pub use summary::{Summaries, groups, paginate, summarize, summarize_sorted, summary_at};
pub use tracked::{Tracked, work};

#[derive(Debug, Clone)]
pub struct Field {
    pub id: u32,
    pub name: String,
    pub kind: FieldKind,
    pub data_type: DataType,
    /// Calculation source for calculated fields, in a form `calc` parses
    /// (field names wrapped as `${…}`).
    pub calc: Option<String>,
    /// Auto-enter calculation of a normal field.
    pub auto_calc: Option<String>,
    /// "Validated by calculation" (`calc` source; `Self` is the value).
    pub validation_calc: Option<String>,
    /// "In range" validation: low and high, as text in the file's formats.
    pub range: Option<(String, String)>,
    /// Table occurrence a calculation is evaluated from (0 if none).
    pub context: u32,
    pub def: fmp12::schema::Field,
}

#[derive(Debug, Clone, Default)]
pub struct Record {
    pub id: u32,
    /// Stored values as text, by field id ([`rep_key`] for repetitions
    /// after the first). A container value is a store id
    /// (`fmstore::containers::Value`, REC-08 §2.2) or a reference path.
    pub values: BTreeMap<u32, String>,
    /// `Get ( RecordModificationCount )`: commits of changes since the
    /// record was created (the file's record key 252, FORMAT.md §13).
    /// Written back on save (`Database::save`; an edited record counts at
    /// least one commit more than the file had).
    pub modifications: u32,
    /// Whether `values` holds the results of the stored calculations
    /// (CAL-03): [`FROM_FILE`] as read from the file, else the
    /// fingerprint of `values` when they were last evaluated here (a
    /// record changed since without [`Database::set_values`] has its
    /// calculations evaluated when read, and all evaluated again at its
    /// next change). `None` for a record built in code
    /// ([`Table::new_record`]): its calculations are evaluated when read.
    pub calc_basis: Option<u64>,
    /// APP-11: style runs of values stored styled, by value key. Each is
    /// made for its own text ([`Styled::text`]); a value changed since is
    /// read with the runs fitted to it ([`Table::styled`]).
    pub styles: BTreeMap<u32, Styled>,
    /// CAL-11 v1.2 §2.8: the styled calculation result last stored in a
    /// value, with the runs it was stored with, so that the styles and
    /// fonts APP-11 gives no stored form survive while the file is open
    /// ([`Database::store_styles`]). Not saved.
    // ponytail: in memory only; write them once their byte form is known
    // (CAL-11 🔸).
    pub calc_styles: BTreeMap<u32, (calc::Value, Option<Styled>)>,
}

pub use fmstore::styled::Styled;

#[derive(Debug, Clone)]
pub struct Table {
    pub id: u32,
    pub name: String,
    pub fields: Vec<Field>,
    pub records: Tracked<Vec<Record>>,
    /// Container data by store id (FORMAT.md §13, "Containers").
    pub containers: BTreeMap<u32, Stored>,
    /// Values of the global fields, by value key (`rep_key`): one per
    /// table, whatever the record (FORMAT.md §13, "Global fields").
    pub globals: Tracked<BTreeMap<u32, String>>,
    /// REC-02 v1.1/v1.2 §2.2: a global being typed or pasted into in the
    /// app, by value key: the value relationships keep using until the
    /// field is exited (the app sets and clears it; a script's Set Field
    /// is seen at once).
    pub held_globals: Tracked<BTreeMap<u32, String>>,
    /// APP-11: style runs of the global values, as [`Record::styles`].
    pub global_styles: BTreeMap<u32, Styled>,
    next_record_id: u32,
}

/// [`Database::known`]: by unique or existing-value field, how many records
/// hold each value; by value list, its items. In lower case (ASCII).
#[derive(Default)]
pub(crate) struct Known {
    values: HashMap<u32, HashMap<String, usize>>,
    lists: HashMap<u32, HashSet<String>>,
}

impl Known {
    /// A record's values went from `old` to `new` (none: no record).
    pub(crate) fn moved(
        &mut self,
        old: Option<&BTreeMap<u32, String>>,
        new: Option<&BTreeMap<u32, String>>,
    ) {
        for (f, n) in &mut self.values {
            if let Some(c) = old
                .and_then(|v| v.get(f))
                .and_then(|s| n.get_mut(&s.to_ascii_lowercase()))
            {
                *c = c.saturating_sub(1);
            }
            if let Some(s) = new.and_then(|v| v.get(f)) {
                *n.entry(s.to_ascii_lowercase()).or_default() += 1;
            }
        }
    }
}

/// Table `table`'s global values (REC-02 §2.1, `t/08`, read by
/// `fmstore`), by value key ([`rep_key`]), and their style runs (APP-11).
type Globals = (BTreeMap<u32, String>, BTreeMap<u32, Styled>);
fn read_globals(bytes: &[u8], table: u32) -> Result<Globals, fmp12::Error> {
    let g = fmstore::records::read_globals(bytes, table).map_err(fmp12::Error::Record)?;
    let keyed = |f: u16, r: u16| rep_key(u32::from(f), u32::from(r));
    let styles = g
        .styles
        .into_iter()
        .flat_map(|(f, reps)| reps.into_iter().map(move |(r, s)| (keyed(f, r), s)))
        .collect();
    let values = g
        .fields
        .into_iter()
        .flat_map(|(f, reps)| reps.into_iter().map(move |(r, t)| (keyed(f, r), t)))
        .collect();
    Ok((values, styles))
}

/// The styles of `values` worth storing: fitted to their text, with an
/// attribute, on a non-empty value (APP-11 §4).
fn fitted(values: &BTreeMap<u32, String>, styles: &BTreeMap<u32, Styled>) -> BTreeMap<u32, Styled> {
    styles
        .iter()
        .filter_map(|(k, s)| {
            let v = values.get(k).filter(|v| !v.is_empty())?;
            Some((*k, s.fit(v).filter(|s| !s.is_plain())?))
        })
        .collect()
}

/// Writes the global values of `globals` that differ from `bytes`'s, with
/// `fmstore` (REC-02 §4: an empty value removes its key).
fn write_globals(
    bytes: &mut Vec<u8>,
    table: u32,
    globals: &BTreeMap<u32, String>,
    styles: &BTreeMap<u32, Styled>,
) -> Result<(), fmp12::Error> {
    let (disk, disk_styles) = read_globals(bytes, table)?;
    let want: BTreeMap<u32, String> = globals
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (*k, v.clone()))
        .collect();
    let want_styles = fitted(&want, styles);
    if disk == want && disk_styles == want_styles {
        return Ok(());
    }
    let keys: BTreeSet<u32> = disk.keys().chain(want.keys()).copied().collect();
    let differs = |k: &u32| disk.get(k) != want.get(k) || disk_styles.get(k) != want_styles.get(k);
    for k in keys.into_iter().filter(differs) {
        let (f, r) = split_rep_key(k);
        let (Ok(f), Ok(r)) = (u16::try_from(f), u16::try_from(r)) else {
            continue;
        };
        let text = want.get(&k).map_or("", String::as_str);
        let done = match want_styles.get(&k) {
            Some(s) => {
                fmstore::records::write_global_styled(bytes, table, f, r, s, Default::default())
            }
            None => {
                fmstore::records::write_global_rep(bytes, table, f, r, text, Default::default())
            }
        };
        done.map_err(fmp12::Error::Record)?;
    }
    Ok(())
}

impl Table {
    /// Whether value key `key` is a global field's (REC-02).
    pub fn is_global(&self, key: u32) -> bool {
        let f = split_rep_key(key).0;
        self.fields.iter().any(|x| x.id == f && x.def.global())
    }

    /// Stored text of value key `key` (`rep_key`) as record `record` sees
    /// it: a global field's is the table's.
    pub fn raw(&self, record: usize, key: u32) -> Option<&String> {
        if self.is_global(key) {
            return self.globals.get(&key);
        }
        self.records.get(record)?.values.get(&key)
    }

    /// APP-11: the style runs of value `key` of record `record` (a
    /// global's are the table's), fitted to its current text; `None`
    /// without an attribute.
    pub fn styled(&self, record: usize, key: u32) -> Option<Styled> {
        let text = self.raw(record, key)?;
        let s = if self.is_global(key) {
            self.global_styles.get(&key)
        } else {
            self.records.get(record)?.styles.get(&key)
        }?;
        s.fit(text).filter(|s| !s.is_plain() && !text.is_empty())
    }

    /// Sets the style runs of value `key` of record `record`; `None`, or
    /// runs without an attribute, makes the value plain (APP-11 T15).
    pub fn set_styled(&mut self, record: usize, key: u32, s: Option<Styled>) {
        let map = if self.is_global(key) {
            &mut self.global_styles
        } else {
            match self.records.get_mut(record) {
                Some(r) => &mut r.styles,
                None => return,
            }
        };
        match s.filter(|s| !s.is_plain()) {
            Some(s) => {
                map.insert(key, s);
            }
            None => {
                map.remove(&key);
            }
        }
    }

    /// [`Self::raw_mut`] for an editor drawn on every frame: the table
    /// counts as unchanged until [`Self::changed`] says the text did.
    pub fn raw_edit(&mut self, record: usize, key: u32) -> Option<&mut String> {
        if self.is_global(key) {
            return Some(self.globals.quiet().entry(key).or_default());
        }
        let r = self.records.quiet().get_mut(record)?;
        Some(r.values.entry(key).or_default())
    }

    /// Gives the records and globals new stamps ([`Tracked`]).
    pub fn changed(&mut self) {
        self.records.changed();
        self.globals.changed();
    }

    /// The stored text to edit in place (created empty).
    pub fn raw_mut(&mut self, record: usize, key: u32) -> Option<&mut String> {
        if self.is_global(key) {
            return Some(self.globals.entry(key).or_default());
        }
        Some(self.records.get_mut(record)?.values.entry(key).or_default())
    }

    /// An empty table (databases built in code, tests).
    pub fn new(id: u32, name: &str, fields: Vec<Field>) -> Table {
        Table {
            id,
            name: name.to_string(),
            fields,
            records: Tracked::default(),
            containers: BTreeMap::new(),
            globals: Tracked::default(),
            held_globals: Tracked::default(),
            global_styles: BTreeMap::new(),
            next_record_id: 0,
        }
    }

    pub fn field(&self, id: u32) -> Option<&Field> {
        self.fields.iter().find(|f| f.id == id)
    }

    pub fn schema(&self) -> fmp12::schema::Table {
        fmp12::schema::Table {
            id: self.id,
            name: self.name.clone(),
            fields: self.fields.iter().map(|f| (f.id, f.def.clone())).collect(),
        }
    }

    pub fn field_by_name(&self, name: &str) -> Option<&Field> {
        self.fields
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// New Record: returns its index.
    pub fn new_record(&mut self) -> usize {
        self.next_record_id += 1;
        self.records.push(Record {
            id: self.next_record_id,
            ..Record::default()
        });
        self.records.len() - 1
    }
}

#[derive(Debug, Clone)]
pub struct Database {
    pub tables: Vec<Table>,
    pub occurrences: Vec<fmp12::graph::TableOccurrence>,
    pub relationships: Vec<fmp12::graph::Relationship>,
    pub layouts: Vec<fmp12::layouts::Layout>,
    pub themes: Vec<fmp12::theme::Theme>,
    pub value_lists: Vec<fmp12::valuelists::ValueList>,
    pub accounts: Vec<fmp12::security::Account>,
    pub privilege_sets: Vec<fmp12::security::PrivilegeSet>,
    /// Formats the file stores dates, times and numbers in.
    pub locale: fmp12::schema::Locale,
    /// File Options › Text › *Data entry* (LOC-01 v1.3 §2.4.1, key 02/18).
    pub data_entry: fmlocale::DataEntryOption,
    /// The logged-in account and the last action its privileges refused.
    pub access: Access,
    /// File › Manage › Custom Functions.
    pub custom_functions: CustomFunctions,
    /// The base folder of external container storage, relative to the
    /// database's folder (REC-08 v1.3 §2.1,
    /// [`fmstore::containers::base_folder`]).
    pub base_folder: String,
    /// The file is protected with encryption at rest (FORMAT.md §17): new
    /// secure-storage containers then take AES-256 keys (`REMO` flag 2).
    pub encrypted_at_rest: bool,
    /// Pictures of graphic layout objects, by store id (`[31].[5]`).
    pub pictures: BTreeMap<u32, fmp12::containers::Stored>,
    /// What the file last loaded or saved holds, so that a save reads
    /// only the records changed since ([`Database::save`]).
    pub saved: SavedRecords,
    /// What the stored calculations depend on, per table (CAL-03).
    pub recalc: Recalc,
    /// SCH-05 v1.4: the open files' windows, for `WindowNames` in any
    /// calculation; set by the application and a running script.
    pub windows: Windows,
    /// SCH-06 §2.3 (`e1`, `e2`): the items of the other files' value lists
    /// that this file's « liste d'un autre fichier » lists show, by (data
    /// source, list id); set by the application.
    // ponytail: a snapshot taken when the file opens and when its value
    // lists change; the other file's later edits show at the next one.
    pub external_lists: BTreeMap<(u32, u32), Vec<String>>,
    /// The other files whose tables this file's occurrences show, set by
    /// the application ([`Database::attach_external`]).
    pub external: ExternalFiles,
    /// In the view of another file whose records can be changed: that file
    /// as it is written ([`Database::into_writable_external`]).
    pub origin: Option<Box<Origin>>,
    /// Match field indexes, built as relationships are followed.
    pub joins: JoinIndexes,
}

/// SCH-05 v1.4 (X13): this file's name and every open file's windows as
/// `(file, window)`, in stacking order, front first.
#[derive(Debug, Clone, Default)]
pub struct Windows {
    pub file: String,
    pub all: Vec<(String, String)>,
    /// The front window as last drawn, for calculations no script runs
    /// (layout calculations, calculation fields): CAL-21
    /// GetLayoutObjectAttribute, the window's `Get` flags.
    pub front: Front,
    /// The session's `$$` variables as last drawn, for the same
    /// calculations (hide conditions, labels, portal filters).
    pub globals: fmstore::runtime::callstack::Vars<Value>,
    /// The active portal row as (occurrence, record): a related field of
    /// that occurrence reads that record, not the first related one. On
    /// [`CREATION_ROW`] it reads none.
    pub portal_row: Option<(u32, usize)>,
}

/// [`Windows::portal_row`]'s record on the portal's empty last row, where
/// setting a field creates a related record.
pub const CREATION_ROW: usize = usize::MAX;

impl Windows {
    /// The active portal row's record when it is one of `records`, the
    /// related records of occurrence `to`; else the first of them.
    fn portal_row_in(&self, to: u32, records: &[usize]) -> Option<usize> {
        if self.portal_row == Some((to, CREATION_ROW)) {
            return None;
        }
        self.portal_row
            .filter(|(o, r)| *o == to && records.contains(r))
            .map(|(_, r)| r)
            .or(records.first().copied())
    }
}

/// What the front window answers for calculation `(table, occurrence,
/// record)`; `None` leaves the calculation engine's default.
pub trait FrontWindow: Send + Sync {
    fn function(
        &self,
        db: &Database,
        at: (u32, u32, Option<usize>),
        name: &str,
        args: &[Value],
    ) -> Option<Value>;
    fn get(&self, db: &Database, at: (u32, u32, Option<usize>), flag: &str) -> Option<Value>;
}

/// [`Windows::front`]: set by the application.
#[derive(Clone, Default)]
pub struct Front(pub Option<std::sync::Arc<dyn FrontWindow>>);

impl std::fmt::Debug for Front {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Front(set)"
        } else {
            "Front(none)"
        })
    }
}

thread_local! {
    /// Inside a [`FrontWindow`] call: a calculation it evaluates (a hide
    /// condition) does not ask it again.
    static IN_FRONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with the front window of `db`, unless already inside it.
fn with_front<T>(db: &Database, f: impl FnOnce(&dyn FrontWindow) -> Option<T>) -> Option<T> {
    let w = db.windows.front.0.as_ref()?;
    if IN_FRONT.with(std::cell::Cell::get) {
        return None;
    }
    IN_FRONT.with(|c| c.set(true));
    let out = f(w.as_ref());
    IN_FRONT.with(|c| c.set(false));
    out
}

impl Windows {
    /// `WindowNames` (no argument: every file's windows; `""`: this
    /// file's; a name: that file's).
    pub fn names(&self, file: Option<&str>) -> String {
        let want = match file {
            Some("") => Some(self.file.as_str()),
            f => f,
        };
        let names: Vec<&str> = self
            .all
            .iter()
            .filter(|(f, _)| want.is_none_or(|w| w.eq_ignore_ascii_case(f)))
            .map(|(_, w)| w.as_str())
            .collect();
        names.join("\r")
    }
}

/// Fingerprints of the records of the last file images loaded or saved
/// ([`Database::save`]): per image (keyed by the fingerprint of its
/// bytes), per table, record id → fingerprint of its stored values. A
/// save from an image not listed reads every record. Shared by clones;
/// the last two images are kept (a clone saved apart does not evict the
/// image the original goes on from).
#[derive(Debug, Clone, Default)]
pub struct SavedRecords(std::sync::Arc<std::sync::Mutex<Vec<(u64, Prints)>>>);

/// Per table, record id → fingerprint of its stored values.
type Prints = BTreeMap<u32, std::collections::HashMap<u32, u64>>;

impl SavedRecords {
    /// The fingerprints of image `file` (a fingerprint of its bytes).
    fn get(&self, file: u64) -> Prints {
        let l = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        l.iter()
            .find(|(f, _)| *f == file)
            .map(|(_, p)| p.clone())
            .unwrap_or_default()
    }

    fn put(&self, file: u64, prints: Prints) {
        let mut l = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        l.retain(|(f, _)| *f != file);
        l.push((file, prints));
        if l.len() > 2 {
            l.remove(0);
        }
    }
}

fn fingerprint<H: std::hash::Hash>(x: &H) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// Fingerprint of a record's stored values (empty ones are not stored).
fn values_print(values: &BTreeMap<u32, String>) -> u64 {
    let stored: Vec<_> = values.iter().filter(|(_, s)| !s.is_empty()).collect();
    fingerprint(&stored)
}

/// The style runs of value `key` fitted to its new text `v` (APP-11:
/// typing keeps the runs; a value replaced as a whole loses them).
fn refit(styles: &mut BTreeMap<u32, Styled>, key: u32, v: &str) {
    if let Some(s) = styles.get(&key) {
        match s.fit(v) {
            Some(n) => {
                styles.insert(key, n);
            }
            None => {
                styles.remove(&key);
            }
        }
    }
}

/// [`values_print`] with the style runs stored with them (APP-11): the
/// same as `values_print` for a record without any.
fn record_print(values: &BTreeMap<u32, String>, styles: &BTreeMap<u32, Styled>) -> u64 {
    let p = values_print(values);
    let s = fitted(values, styles);
    if s.is_empty() {
        p
    } else {
        fingerprint(&(p, s))
    }
}

/// The file's custom functions, as listed and as the calculation engine
/// calls them.
#[derive(Debug, Clone, Default)]
pub struct CustomFunctions {
    /// Folders included, in display order.
    pub list: Vec<fmp12::custom_functions::CustomFunction>,
    /// Calculation of each function (by id) as FileMaker shows it.
    pub formulas: BTreeMap<u32, String>,
    /// By lower-case name, parsed.
    pub by_name: std::collections::HashMap<String, std::sync::Arc<calc::CustomFunction>>,
}

impl CustomFunctions {
    fn load(file: &fmp12::File, names: &EvalNames) -> Result<Self, fmp12::Error> {
        use fmp12::custom_functions::Kind;
        let list = fmp12::custom_functions::read(file)?;
        let fns: Vec<_> = list.iter().filter(|f| f.kind == Kind::Function).collect();
        let shown = fmp12::calc::FileNames::load(file)?;
        let mut out = CustomFunctions::default();
        for f in &fns {
            out.formulas.insert(f.id, f.formula(&shown));
            // The engine's spelling of field names (`${…}`).
            let src = fmp12::calc::decompile(&f.tokens, 0, names).unwrap_or_default();
            let c = calc::CustomFunction::new(&f.name, f.params.clone(), &src, &|n| {
                fns.iter()
                    .find(|g| g.name.eq_ignore_ascii_case(n))
                    .map(|g| g.params.len())
            });
            out.by_name
                .insert(f.name.to_lowercase(), std::sync::Arc::new(c));
        }
        out.list = list;
        Ok(out)
    }
}

pub use external::{ExternalFiles, Origin};

pub use access::{
    ADMIN_ACCOUNT, Action, DENIED_MESSAGE, FIELD_DENIED, NO_ACCESS_TEXT, NO_ACCOUNT, PRIVILEGES,
    RECORD_DENIED,
};

/// Who is logged in (`None`: a database built in memory, no restrictions)
/// and the error of the last refused action.
#[derive(Debug, Clone, Default)]
pub struct Access {
    pub session: Option<fmp12::security::Session>,
    pub denied: Option<u32>,
    /// The file's accounts and privileges, with the changes script steps
    /// made (Add Account, Change Password…).
    pub security: Option<fmp12::security::Security>,
    /// Those changes, each with the account that made it: FileMaker
    /// commits a step's change as the account running it, so
    /// [`Database::save`] writes them in order, each authorized by its own
    /// session.
    pub pending: Vec<(fmp12::security::Session, fmp12::security::Security)>,
    /// The file is read-only on disk: the account steps give 6 and write
    /// nothing (SEC-01 v1.2 L20).
    pub read_only: bool,
    /// The records (table, index) the account may not view, in a file
    /// another one shows ([`Database::into_external`]).
    pub hidden: BTreeSet<(u32, usize)>,
    /// A script with full access privileges is running a step (CAL-30
    /// §2.3): nothing is refused.
    pub elevated: bool,
    /// The layout the user, or a Data API request, works on records
    /// through: its « Records via this layout » privilege applies too.
    /// `None` while a script runs (Claris help: layout privileges do not
    /// protect the data from scripts).
    pub layout: Option<u32>,
    /// The records (table, record id) this account made, or was let edit,
    /// and has not committed: a limited right is judged on the committed
    /// record, not on the open edit (FileMaker 26; 🔸 for a new record).
    pub open: BTreeSet<(u32, u32)>,
}

/// Names for decompiling calculations into `calc`-parsable source.
struct EvalNames<'a> {
    tables: &'a [fmp12::schema::Table],
    tos: &'a [fmp12::graph::TableOccurrence],
    customs: Vec<(u32, String)>,
}

impl fmp12::calc::Names for EvalNames<'_> {
    fn field(&self, to: u32, field: u32) -> Option<String> {
        let bt = self.tos.iter().find(|t| t.id == to)?.base_table;
        let t = self.tables.iter().find(|t| t.id == bt)?;
        Some(format!("${{{}}}", t.fields.get(&field)?.name))
    }
    fn occurrence(&self, to: u32) -> Option<String> {
        Some(format!(
            "${{{}}}",
            self.tos.iter().find(|t| t.id == to)?.name
        ))
    }
    fn custom_function(&self, id: u32) -> Option<String> {
        let (_, n) = self.customs.iter().find(|(i, _)| *i == id)?;
        Some(n.clone())
    }
}

impl Database {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, fmp12::Error> {
        Self::load(&fmp12::File::open(path)?)
    }

    /// Loads a file, logged in by its File Options ("Log in using").
    /// A protected file gives [`fmp12::Error::LoginRequired`]: open it with
    /// [`Database::load_as`].
    pub fn load(file: &fmp12::File) -> Result<Self, fmp12::Error> {
        let sec = crate::access::load_security(file)?;
        if sec.accounts.is_empty() {
            return Self::load_with(file, None);
        }
        let session = sec.login_auto().ok_or(fmp12::Error::LoginRequired)?;
        Self::load_with(file, Some(session))
    }

    fn load_with(
        file: &fmp12::File,
        session: Option<fmp12::security::Session>,
    ) -> Result<Self, fmp12::Error> {
        Self::load_except(file, session, &BTreeSet::new())
    }

    /// [`Database::load_with`] without the records and containers of the
    /// tables `kept` ([`Database::reload_schema`] keeps the ones in memory).
    pub(crate) fn load_except(
        file: &fmp12::File,
        session: Option<fmp12::security::Session>,
        kept: &BTreeSet<u32>,
    ) -> Result<Self, fmp12::Error> {
        let schema = fmp12::schema::tables(file)?;
        let occurrences = fmp12::graph::table_occurrences(file)?;
        // Calculation token streams of calculated fields: (table, field) -> (key 4, key 5).
        let mut streams: BTreeMap<(u32, u32), (Vec<u8>, Vec<u8>)> = BTreeMap::new();
        // Validation calculations (sub-node 25). (Range bounds, keys 33 and
        // 34, come with the schema: SCH-03.)
        let mut checks: BTreeMap<(u32, u32), (Vec<u8>, Vec<u8>)> = BTreeMap::new();
        file.walk_where(
            |_, b| b == Some(3),
            |path, c| {
                let (Some(p), fmp12::Chunk::Kv { key, data }) = (fmp12::int_path(path), c) else {
                    return;
                };
                let e = match p.as_slice() {
                    [t, 3, 5, f, 5] => streams.entry((*t, *f)).or_default(),
                    [t, 3, 5, f, 25] => checks.entry((*t, *f)).or_default(),
                    _ => return,
                };
                match key {
                    4 => e.0 = data.to_vec(),
                    5 => e.1.extend_from_slice(data),
                    _ => {}
                }
            },
        )?;
        let named = [&schema, file.external_tables()].concat();
        let names = EvalNames {
            tables: &named,
            tos: &occurrences,
            customs: fmp12::custom_functions::read(file)?
                .into_iter()
                .map(|f| (f.id, f.name))
                .collect(),
        };
        let custom_functions = CustomFunctions::load(file, &names)?;
        let mut tables = Vec::new();
        for t in &schema {
            let fields = t
                .fields
                .iter()
                .map(|(id, f)| {
                    let stream = streams.get(&(t.id, *id));
                    let context = stream
                        .and_then(|(k4, _)| fmp12::calc::context(k4))
                        .unwrap_or(0);
                    let source =
                        stream.and_then(|(_, k5)| fmp12::calc::decompile(k5, context, &names).ok());
                    // The same node holds a calculated field's formula or an auto-enter calculation.
                    let (calc, auto_calc) = if f.kind() == FieldKind::Calculated {
                        (source, None)
                    } else {
                        (None, source.filter(|_| f.auto_calculation()))
                    };
                    let v = f.validation();
                    let validation_calc = checks
                        .get(&(t.id, *id))
                        .filter(|_| v.calculation)
                        .and_then(|(k4, k5)| {
                            let to = fmp12::calc::context(k4).unwrap_or(context);
                            fmp12::calc::decompile(k5, to, &names).ok()
                        });
                    Field {
                        id: *id,
                        name: f.name.clone(),
                        kind: f.kind(),
                        data_type: f.data_type(),
                        calc,
                        auto_calc,
                        validation_calc,
                        range: v.range.then(|| f.range.clone()),
                        context,
                        def: f.clone(),
                    }
                })
                .collect();
            let skip = kept.contains(&t.id);
            let records: Vec<Record> = if skip {
                Vec::new()
            } else {
                fmp12::schema::records_counted(file, t)?
                    .into_iter()
                    .map(|(id, (values, modifications, styles))| Record {
                        id,
                        values,
                        modifications,
                        // FileMaker stores the results in the record.
                        calc_basis: Some(FROM_FILE),
                        styles,
                        calc_styles: BTreeMap::new(),
                    })
                    .collect()
            };
            let last = fmp12::save::last_record_id(file, t.id)?;
            let globals = read_globals(file.bytes(), t.id)?;
            tables.push(Table {
                id: t.id,
                name: t.name.clone(),
                // FileMaker never reuses the id of a deleted record.
                next_record_id: records.iter().map(|r| r.id).fold(last, u32::max),
                fields,
                records: records.into(),
                containers: if skip {
                    BTreeMap::new()
                } else {
                    fmp12::containers::read(file, t.id)?
                },
                globals: globals.0.into(),
                held_globals: Tracked::default(),
                global_styles: globals.1,
            });
        }
        let saved = SavedRecords::default();
        let prints = tables
            .iter()
            .filter(|t| !kept.contains(&t.id))
            .map(|t| {
                let p = t
                    .records
                    .iter()
                    .map(|r| (r.id, record_print(&r.values, &r.styles)));
                (t.id, p.collect())
            })
            .collect();
        saved.put(fingerprint(&file.bytes()), prints);
        Ok(Database {
            saved,
            recalc: Recalc::default(),
            windows: Windows::default(),
            external_lists: Default::default(),
            external: Default::default(),
            origin: None,
            joins: Default::default(),
            tables,
            relationships: fmp12::graph::relationships(file)?,
            layouts: fmp12::layouts::layouts(file)?,
            themes: fmp12::theme::themes(file)?,
            value_lists: fmp12::valuelists::value_lists(file)?,
            accounts: fmp12::security::accounts(file)?,
            privilege_sets: fmp12::security::privilege_sets(file)?,
            locale: {
                let mut l = fmp12::schema::locale(file)?;
                l.elements = format::read_elements(file.bytes(), l.language);
                l
            },
            data_entry: fmstore::file_options::read_data_entry(file.bytes())
                .ok()
                .flatten()
                .map(fmstore::file_options::TextEntry::option)
                .unwrap_or_default(),
            occurrences,
            custom_functions,
            base_folder: fmstore::containers::base_folder(file.bytes()).unwrap_or_default(),
            encrypted_at_rest: file.is_encrypted(),
            pictures: fmp12::containers::layout_pictures(file)?,
            access: Access {
                session,
                denied: None,
                security: Some(fmp12::security::Security::load(file)?),
                pending: Vec::new(),
                read_only: false,
                hidden: BTreeSet::new(),
                elevated: false,
                layout: None,
                open: BTreeSet::new(),
            },
        })
    }

    /// A table of this file, or of another file it shows.
    pub fn table(&self, id: u32) -> Option<&Table> {
        self.tables
            .iter()
            .find(|t| t.id == id)
            .or_else(|| self.foreign(id)?.table(id))
    }

    /// The file locale (LOC-01): the preset nearest the file's language.
    /// Conversions and `Evaluate` follow it.
    pub fn file_locale(&self) -> calc::Locale {
        format::elements(&self.locale)
    }

    /// The Use System Formats state on opening the file (LOC-01 §2.3):
    /// from its *Data entry* choice.
    // ponytail: « Ask » shows no dialog and takes the system's settings,
    // as `fmlocale::active_locale` does.
    pub fn system_formats_on_open(&self) -> bool {
        let system = fmlocale::system_locale();
        fmlocale::UseSystemFormats::on_open(self.data_entry, self.file_locale(), system, || {
            fmlocale::AskChoice::System
        })
        .0
    }

    /// Whether the file's formats differ from the system's: Format › Use
    /// System Formats is shown only then (LOC-01 v1.4 §2.10).
    pub fn formats_differ(&self) -> bool {
        self.file_locale() != fmlocale::system_locale()
    }

    /// The active locale (LOC-01 §2.4.1): the system's in Use System
    /// Formats state 1, the file's in state 0. A formula the user types is
    /// read with it (its decimal separator).
    pub fn active_locale(&self) -> calc::Locale {
        calc::functions::use_system_formats().active(self.file_locale(), fmlocale::system_locale())
    }

    /// Applies a schema edit ("Manage Database") to `file`, which must be
    /// the file this database was loaded from, and reloads the schema
    /// (tables, fields, occurrences, layouts). Records not saved yet are
    /// kept; values of deleted fields and tables are dropped.
    pub fn edit_schema<T>(
        &mut self,
        file: &mut fmp12::File,
        edit: impl FnOnce(&mut Editor) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        self.may_edit_schema()?;
        self.edit_file(file, edit)
    }

    fn edit_file<T>(
        &mut self,
        file: &mut fmp12::File,
        edit: impl FnOnce(&mut Editor) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        let mut ed = Editor::open(file)?;
        let out = edit(&mut ed)?;
        self.reload(file, ed.finish()?)?;
        Ok(out)
    }

    /// Replaces `file` with `bytes`, the same file with its schema changed
    /// (a schema edit, or a paste through `fmstore::clipboard`), and
    /// reloads the schema as [`Database::edit_schema`] does.
    pub fn reload_schema(
        &mut self,
        file: &mut fmp12::File,
        bytes: Vec<u8>,
    ) -> Result<(), EditError> {
        self.may_edit_schema()?;
        self.reload(file, bytes)
    }

    /// SEC-02 §2.1: the schema is changed with full access only, as the
    /// Manage dialogs and script steps open.
    pub fn may_edit_schema(&self) -> Result<(), EditError> {
        if self.full_access() {
            return Ok(());
        }
        Err(EditError::Invalid(DENIED_MESSAGE.into()))
    }

    fn reload(&mut self, file: &mut fmp12::File, bytes: Vec<u8>) -> Result<(), EditError> {
        let new = file.replaced(bytes)?;
        let kept = self.tables.iter().map(|t| t.id).collect();
        let mut fresh = Database::load_except(&new, self.access.session.clone(), &kept)?;
        // Calculations defined or changed, by table (CAL-03 §2.1).
        let mut defined = Vec::new();
        for t in fresh.tables.iter_mut() {
            let Some(old) = self.tables.iter_mut().find(|o| o.id == t.id) else {
                continue;
            };
            let changed: Vec<u32> = t
                .fields
                .iter()
                .filter(|f| f.kind == FieldKind::Calculated)
                .filter(|f| {
                    old.field(f.id).is_none_or(|o| {
                        o.kind != f.kind
                            || o.calc != f.calc
                            || o.def.stored() != f.def.stored()
                            || o.def.global() != f.def.global()
                            || repetitions(o) != repetitions(f)
                            || o.def.store_options().skip_if_refs_empty()
                                != f.def.store_options().skip_if_refs_empty()
                    })
                })
                .map(|f| f.id)
                .collect();
            defined.push((t.id, changed));
            let ids: BTreeSet<u32> = t.fields.iter().map(|f| f.id).collect();
            t.records = std::mem::take(&mut old.records);
            for r in t.records.iter_mut() {
                r.values.retain(|f, _| ids.contains(&split_rep_key(*f).0));
            }
            t.containers = std::mem::take(&mut old.containers);
            // Global values typed since the last save stay (REC-02 §2.3),
            // for the fields still global.
            let globals = std::mem::take(&mut old.globals);
            t.globals = globals
                .into_iter()
                .filter(|(k, _)| t.is_global(*k))
                .collect::<BTreeMap<_, _>>()
                .into();
            // Serial next values advanced in memory (REC-06 §2.2) stay,
            // unless the edit set the field's next value itself.
            let mut before_fields = None;
            for f in t.fields.iter_mut().filter(|f| f.def.auto_serial()) {
                let Some(o) = old
                    .field(f.id)
                    .filter(|o| o.def.serial_next != f.def.serial_next)
                else {
                    continue;
                };
                // The file's catalog before the edit, read when needed.
                let before = before_fields
                    .get_or_insert_with(|| {
                        fmstore::fields::read_fields(file.bytes(), t.id).unwrap_or_default()
                    })
                    .fields
                    .get(&f.id)
                    .and_then(|x| x.side.next_serial.clone());
                if before.as_deref() == Some(f.def.serial_next.as_str()) {
                    f.def.serial_next = o.def.serial_next.clone();
                }
            }
            t.next_record_id = t.next_record_id.max(old.next_record_id);
        }
        fresh.external_lists = std::mem::take(&mut self.external_lists);
        fresh.external = std::mem::take(&mut self.external);
        // A full-access script's step or a layout command may reload twice.
        fresh.access.elevated = self.access.elevated;
        fresh.access.layout = self.access.layout;
        *self = fresh;
        *file = new;
        for (t, fields) in defined {
            self.redefine(t, &fields);
        }
        Ok(())
    }

    /// Adds a custom function; returns its id.
    pub fn add_custom_function(
        &mut self,
        file: &mut fmp12::File,
        spec: &CustomFunctionSpec,
    ) -> Result<u32, EditError> {
        self.edit_schema(file, |ed| ed.add_custom_function(spec))
    }

    /// Replaces custom function `id`.
    pub fn set_custom_function(
        &mut self,
        file: &mut fmp12::File,
        id: u32,
        spec: &CustomFunctionSpec,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.set_custom_function(id, spec))
    }

    /// Deletes custom function `id`.
    pub fn delete_custom_function(
        &mut self,
        file: &mut fmp12::File,
        id: u32,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.delete_custom_function(id))
    }

    /// Reads the files of containers kept in open external storage, from
    /// the folder `dir` of the database (FORMAT.md §13). Files that are
    /// missing, or whose size or MD5 is not the stored one (as
    /// `fmstore::containers::read` refuses them), stay unread (FileMaker
    /// then shows the file name only). Secure storage files are read at
    /// their SEC-04 path and decrypted (the stored MD5 refuses nothing,
    /// SEC-04 §2.5).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_external_containers(&mut self, dir: &std::path::Path) {
        use fmstore::containers::{DirDisk, Disk, md5};
        let base = self.external_base(dir);
        let disk = DirDisk(base);
        for t in self.tables.iter_mut() {
            for s in t.containers.values_mut() {
                let Some(x) = s.external() else { continue };
                if let Some(p) = x.path() {
                    s.external_data = disk
                        .read(&p)
                        .ok()
                        .filter(|b| b.len() as u64 == x.size && md5(b) == x.md5);
                    continue;
                }
                s.external_data = s
                    .secure_path()
                    .and_then(|p| disk.read(&p).ok())
                    .and_then(|b| s.decrypt_secure(&b));
            }
        }
    }

    /// Writes the files of containers kept in external storage into the
    /// folder `dir` of the database the records were saved to, in
    /// FileMaker's layout (`<base directory>/<Table>/<Field>/<name>`, or
    /// encrypted under `<base directory>/Secure/…`).
    /// Files already there are left alone. Returns the files written.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn write_external_containers(
        &self,
        dir: &std::path::Path,
    ) -> std::io::Result<Vec<std::path::PathBuf>> {
        use fmstore::containers::{DirDisk, Disk};
        let base = self.external_base(dir);
        let mut disk = DirDisk(base.clone());
        let mut out = Vec::new();
        for t in &self.tables {
            for s in t.containers.values() {
                let (Some(p), Some(data)) = (
                    s.external()
                        .and_then(|x| x.path().or_else(|| s.secure_path())),
                    s.external_data
                        .as_ref()
                        .and_then(|d| match s.streams.get(b"ENCR") {
                            Some(_) => s.encrypt_secure(),
                            None => Some(d.clone()),
                        }),
                ) else {
                    continue;
                };
                let path = base.join(&p);
                if path.exists() {
                    continue;
                }
                disk.write(&p, &data)?;
                out.push(path);
            }
        }
        Ok(out)
    }

    /// Carries the containers kept outside over to a copy with
    /// (`at_rest`) or without encryption at rest, as FileMaker Server 26's
    /// FMDeveloperTool `--enableEncryption` / `--removeEncryption` do
    /// (FORMAT.md §13): secure storage gets new keys (`REMO` flag 1 ↔ 2)
    /// and with encryption at rest open storage moves into secure storage
    /// unless `keep_open` (Keep Open Storage). The files must have been
    /// read ([`Self::read_external_containers`]); `Err` names one that
    /// was not. `Ok(true)` when a container changed.
    pub fn rekey_external_containers(
        &mut self,
        at_rest: bool,
        keep_open: bool,
    ) -> Result<bool, String> {
        use fmp12::containers::Storage;
        self.encrypted_at_rest = at_rest;
        let mut changed = false;
        for t in self.tables.iter_mut() {
            for s in t.containers.values_mut() {
                let Some(x) = s.external() else { continue };
                let fewer_folders = match x.storage {
                    Storage::Open if !at_rest || keep_open => continue,
                    Storage::Open => false,
                    Storage::Secure { fewer_folders } => {
                        let flag = s.streams.get(b"REMO").and_then(|r| r.first()).copied();
                        if flag.is_some_and(|f| (f & 3 == 2) == at_rest) {
                            continue;
                        }
                        fewer_folders
                    }
                };
                if s.external_data.is_none() {
                    return Err(format!("{}: {}", s.name, x.path().unwrap_or(x.file)));
                }
                *s = s
                    .clone()
                    .into_secure(t.id, fewer_folders, at_rest)
                    .ok_or_else(|| s.name.clone())?;
                changed = true;
            }
        }
        Ok(changed)
    }

    /// The base folder of external storage ("[database location]/…").
    // ponytail: other base directories and absolute ones are not used.
    #[cfg(not(target_arch = "wasm32"))]
    fn external_base(&self, dir: &std::path::Path) -> std::path::PathBuf {
        dir.join(&self.base_folder)
    }

    /// Adds a table (with its occurrence and layout); returns its id.
    pub fn add_table(&mut self, file: &mut fmp12::File, name: &str) -> Result<u32, EditError> {
        self.edit_schema(file, |ed| ed.add_table(name).map(|(t, _, _)| t))
    }

    /// Adds a field to table `table`; returns its id.
    pub fn add_field(
        &mut self,
        file: &mut fmp12::File,
        table: u32,
        spec: &FieldSpec,
    ) -> Result<u32, EditError> {
        self.edit_schema(file, |ed| ed.add_field(table, spec))
    }

    /// Replaces a field's definition (name, type, options).
    pub fn set_field(
        &mut self,
        file: &mut fmp12::File,
        table: u32,
        field: u32,
        spec: &FieldSpec,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.set_field(table, field, spec))
    }

    pub fn rename_table(
        &mut self,
        file: &mut fmp12::File,
        table: u32,
        name: &str,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.rename_table(table, name))
    }

    pub fn delete_table(&mut self, file: &mut fmp12::File, table: u32) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.delete_table(table))
    }

    pub fn rename_field(
        &mut self,
        file: &mut fmp12::File,
        table: u32,
        field: u32,
        name: &str,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.rename_field(table, field, name))
    }

    pub fn delete_field(
        &mut self,
        file: &mut fmp12::File,
        table: u32,
        field: u32,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.delete_field(table, field))
    }

    /// Adds a table occurrence of `table`; returns its id.
    pub fn add_occurrence(
        &mut self,
        file: &mut fmp12::File,
        table: u32,
        name: &str,
    ) -> Result<u32, EditError> {
        self.edit_schema(file, |ed| ed.add_occurrence(table, name))
    }

    pub fn rename_occurrence(
        &mut self,
        file: &mut fmp12::File,
        to: u32,
        name: &str,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.rename_occurrence(to, name))
    }

    pub fn delete_occurrence(&mut self, file: &mut fmp12::File, to: u32) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.delete_occurrence(to))
    }

    /// Adds a relationship; returns its id.
    pub fn add_relationship(
        &mut self,
        file: &mut fmp12::File,
        spec: &RelationshipSpec,
    ) -> Result<u32, EditError> {
        self.edit_schema(file, |ed| ed.add_relationship(spec))
    }

    pub fn set_relationship(
        &mut self,
        file: &mut fmp12::File,
        id: u32,
        spec: &RelationshipSpec,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.set_relationship(id, spec))
    }

    pub fn delete_relationship(
        &mut self,
        file: &mut fmp12::File,
        id: u32,
    ) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.delete_relationship(id))
    }

    /// Adds a value list; returns its id.
    pub fn add_value_list(
        &mut self,
        file: &mut fmp12::File,
        name: &str,
        source: &fmp12::valuelists::Source,
    ) -> Result<u32, EditError> {
        self.edit_schema(file, |ed| ed.add_value_list(name, source))
    }

    /// Changes a value list, one the account may modify: a field's
    /// « Modifier… » entry needs no full access.
    pub fn set_value_list(
        &mut self,
        file: &mut fmp12::File,
        id: u32,
        name: &str,
        source: &fmp12::valuelists::Source,
    ) -> Result<(), EditError> {
        if self.value_list_access(id) != fmp12::security::MODIFIABLE {
            self.may_edit_schema()?;
        }
        self.edit_file(file, |ed| ed.set_value_list(id, name, source))
    }

    pub fn delete_value_list(&mut self, file: &mut fmp12::File, id: u32) -> Result<(), EditError> {
        self.edit_schema(file, |ed| ed.delete_value_list(id))
    }

    /// The bytes of `original` (the file this database was loaded from)
    /// with the current records of every table: new, edited and deleted
    /// records are written, everything else is kept. Stored calculations
    /// of new and edited records are evaluated first, as FileMaker does on
    /// commit (it does not recompute them when opening a file).
    /// ponytail: results are written in US formats (`Value::to_text`).
    pub fn save(&self, original: &fmp12::File) -> Result<Vec<u8>, fmp12::Error> {
        let schema = fmp12::schema::tables(original)?;
        // The records the file holds, as fingerprints: those of the last
        // load or save when `original` is that image, else read here.
        let saved = self.saved.get(fingerprint(&original.bytes()));
        let mut data = BTreeMap::new();
        let mut counts = BTreeMap::new();
        let mut prints = BTreeMap::new();
        let mut styled = fmp12::save::StyledChanges::new();
        for t in &self.tables {
            let Some(s) = schema.iter().find(|s| s.id == t.id) else {
                continue;
            };
            let known = saved.get(&t.id);
            // A record whose values are those of the file is unchanged.
            let same = |r: &Record| {
                known.is_some_and(|k| k.get(&r.id) == Some(&record_print(&r.values, &r.styles)))
            };
            // The file's values of the other records.
            let old = match known {
                Some(_) => {
                    let ids: Vec<u32> = t
                        .records
                        .iter()
                        .filter(|r| !same(r))
                        .map(|r| r.id)
                        .collect();
                    fmp12::schema::records_of(original, s, &ids)?
                }
                None => fmp12::schema::records_counted(original, s)?
                    .into_iter()
                    .map(|(r, (v, _, st))| (r, (v, st)))
                    .collect(),
            };
            let mut print: std::collections::HashMap<u32, u64> = match known {
                Some(k) => k.clone(),
                None => old
                    .iter()
                    .map(|(r, (v, st))| (*r, record_print(v, st)))
                    .collect(),
            };
            let calcs: Vec<&Field> = t
                .fields
                .iter()
                .filter(|f| f.calc.is_some() && f.def.stored() && !f.def.global())
                .collect();
            // The values typed in (not calculated), compared without copies.
            let input = |(f, s): &(&u32, &String)| {
                !s.is_empty() && !calcs.iter().any(|c| c.id == split_rep_key(**f).0)
            };
            let mut changed = BTreeMap::new();
            for (i, r) in t.records.iter().enumerate() {
                if same(r) {
                    continue;
                }
                let mut values = r.values.clone();
                let typed = |o: &BTreeMap<u32, String>| {
                    o.iter().filter(input).eq(values.iter().filter(input))
                };
                if !old.get(&r.id).is_some_and(|(o, _)| typed(o)) {
                    for c in &calcs {
                        for n in 1..=repetitions(c) {
                            let v = stored_text(&self.value_rep(t.id, i, c.id, n), &self.locale);
                            // Refused by the writer below, but only after
                            // the others (up to 65535, minutes).
                            if n > import::LAST_REPETITION && !v.is_empty() {
                                let (field, rep) = (c.id, n);
                                return Err(fmp12::Error::Repetition { field, rep });
                            }
                            values.insert(rep_key(c.id, n), v);
                        }
                    }
                }
                // Empty values are not stored.
                values.retain(|_, s| !s.is_empty());
                let stored = |o: &BTreeMap<u32, String>| {
                    o.iter().filter(|(_, s)| !s.is_empty()).eq(values.iter())
                };
                let styles = fitted(&values, &r.styles);
                if !old
                    .get(&r.id)
                    .is_some_and(|(o, st)| stored(o) && fitted(o, st) == styles)
                {
                    print.insert(r.id, record_print(&values, &r.styles));
                    changed.insert(r.id, Some(values));
                    styled.entry(t.id).or_default().insert(r.id, styles);
                }
            }
            let ids: BTreeSet<u32> = t.records.iter().map(|r| r.id).collect();
            for gone in print.keys().filter(|r| !ids.contains(r)) {
                changed.insert(*gone, None);
            }
            print.retain(|r, _| ids.contains(r));
            prints.insert(t.id, print);
            if !changed.is_empty() {
                let mods = t.records.iter().map(|r| (r.id, r.modifications));
                counts.insert(t.id, mods.collect());
                data.insert(t.id, (ids, changed));
            }
        }
        let bytes = fmp12::save::save_record_changes_styled(original, &data, &styled, &counts)?;
        // Global values (REC-02): `t/08`, written by fmstore.
        let mut bytes = bytes;
        for t in &self.tables {
            write_globals(&mut bytes, t.id, &t.globals, &t.global_styles)?;
        }
        // Container data: files inserted since, use counts, unused files.
        let stores = self
            .tables
            .iter()
            .map(|t| (t.id, t.containers.clone()))
            .collect();
        let bytes = fmp12::containers::save_containers(&original.with_records(bytes)?, &stores)?;
        // Serial numbers (REC-06 §2.2): the next value in memory, advanced
        // by every assignment and by Set Next Serial Value, is the field's
        // `0C`.
        let saved = original.with_records(bytes)?;
        let mut moves = Vec::new();
        for t in &self.tables {
            let serial = t
                .fields
                .iter()
                .filter(|f| f.def.auto_serial() && !f.def.global());
            let mut on_disk = None;
            for f in serial {
                // Read without an editor: opening one costs seconds on a
                // large file; the catalog alone is cheap.
                let fc = match &on_disk {
                    Some(fc) => fc,
                    None => on_disk.insert(
                        fmstore::fields::read_fields(saved.bytes(), t.id)
                            .map_err(fmp12::Error::Store)?,
                    ),
                };
                let next = fc
                    .fields
                    .get(&f.id)
                    .and_then(|x| x.side.next_serial.clone());
                // An emptied next value (Set Next Serial Value `""`) is
                // written: `0C` present, empty (REC-06 v1.2 V03).
                if next.as_deref() != Some(f.def.serial_next.as_str())
                    && (next.is_some() || !f.def.serial_next.is_empty())
                {
                    moves.push((t.id, f.id, f.def.serial_next.clone()));
                }
            }
        }
        let mut out = saved.bytes().to_vec();
        for (t, f, next) in moves {
            fmstore::records::set_next_serial_value(&mut out, t, f, &next, Default::default())
                .map_err(fmp12::Error::Record)?;
        }
        let out = self.save_security(out)?;
        // The records of `out`.
        self.saved.put(fingerprint(&out.as_slice()), prints);
        Ok(out)
    }

    /// Occurrence and field id of the merge field `<<name>>` on a layout
    /// of occurrence `layout_to`: `TO::Field`, `Field`, or the reference
    /// FileMaker stores ([`fmp12::layouts::merge_ref`]).
    pub fn merge_field(&self, name: &str, layout_to: u32) -> Option<(u32, u32)> {
        if let Some(r) = fmp12::layouts::merge_ref(name) {
            return Some(r);
        }
        let (to_name, field) = name.split_once("::").unwrap_or(("", name));
        let to = self
            .occurrences
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(to_name))
            .map_or(layout_to, |o| o.id);
        Some((to, self.table_of(to)?.field_by_name(field)?.id))
    }

    /// `text` with its stored merge references spelled as Layout mode
    /// shows them: `<<Field>>` for a field of `layout_to`, else
    /// `<<TO::Field>>`. Merge fields by name and unknown ones stay as is
    /// (LAY-09 §2.3, placeholders found by `fmstore::merge::scan`).
    pub fn merge_names(&self, text: &str, layout_to: u32) -> String {
        fmstore::merge::scan(text, |open, inner| {
            let (to, f) = fmp12::layouts::merge_ref(inner).filter(|_| open == '<')?;
            let field = &self.table_of(to)?.field(f)?.name;
            if to == layout_to {
                return Some(format!("<<{field}>>"));
            }
            let o = self.occurrences.iter().find(|o| o.id == to)?;
            Some(format!("<<{}::{field}>>", o.name))
        })
    }

    /// `text` typed in Layout mode with its merge fields by name
    /// (`<<Field>>`, `<<TO::Field>>`) stored by reference, as FileMaker
    /// stores typed and plain pasted text (LAY-09 v1.2 §2.4): the prefix
    /// says whether the occurrence was written. References already stored,
    /// variables and unknown names stay as they are. Symbols typed under
    /// their names are stored as numbers (`{{NuméroPage}}` → `{{1015}}`,
    /// §2.3).
    pub fn merge_stored(&self, text: &str, layout_to: u32) -> String {
        fmstore::merge::scan(text, |open, inner| {
            if open == '{' {
                return fmstore::merge::symbol_number(inner).map(|n| format!("{{{{{n}}}}}"));
            }
            if fmp12::layouts::merge_ref(inner).is_some() {
                return None;
            }
            let qualified = inner.contains("::");
            if qualified
                && !self.occurrences.iter().any(|o| {
                    inner
                        .split("::")
                        .next()
                        .is_some_and(|n| o.name.eq_ignore_ascii_case(n))
                })
            {
                return None;
            }
            let (to, f) = self.merge_field(inner, layout_to)?;
            Some(format!(
                "<<{}>>",
                fmp12::layouts::merge_ref_text(to, f, qualified)
            ))
        })
    }

    /// Changes whenever a record or a global of a table does, the other
    /// files' tables included ([`Tracked`]);
    /// the same as before means the same data.
    pub fn data_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for t in &self.tables {
            (
                t.id,
                t.records.stamp(),
                t.globals.stamp(),
                t.held_globals.stamp(),
            )
                .hash(&mut h);
        }
        for d in self.external.values().flatten() {
            d.data_stamp().hash(&mut h);
        }
        h.finish()
    }

    /// Base table of a table occurrence; none for an occurrence of
    /// another file's table (SCH-04 §2.5) while that file is not open.
    pub fn table_of(&self, to: u32) -> Option<&Table> {
        let o = self.occurrences.iter().find(|o| o.id == to)?;
        self.table(o.base_table)
    }

    /// Typed value of a field in a record (calculated fields are evaluated).
    pub fn value(&self, table: u32, record: usize, field: u32) -> Value {
        self.value_rep(table, record, field, 1)
    }

    /// Typed value of repetition `rep` (1-based) of a field; empty beyond
    /// the field's repetitions.
    /// APP-11: the style runs of repetition `rep` of a field's value
    /// ([`Table::styled`]); `None` for a plain value.
    pub fn styled_rep(&self, table: u32, record: usize, field: u32, rep: u32) -> Option<Styled> {
        self.table(table)?.styled(record, rep_key(field, rep))
    }

    pub fn value_rep(&self, table: u32, record: usize, field: u32, rep: u32) -> Value {
        self.value_in(table, record, field, rep, None)
    }

    /// Like [`Database::value_rep`], as a window showing `found` sees it:
    /// a summary field summarizes the found set in its sort order (running
    /// totals, subtotaled fractions), and calculations see the found set
    /// (GetSummary, GetNthRecord, `Get ( RecordNumber )`…). `None`, or a
    /// found set of another table: every record, unsorted.
    /// Empty where the account may not see the value, so that nothing it
    /// asks for (a find, a sort, a summary, a script's calculation,
    /// ExecuteSQL) tells it; the real value for the file's own work
    /// ([`access::ForFile`]).
    pub fn value_in(
        &self,
        table: u32,
        record: usize,
        field: u32,
        rep: u32,
        found: Option<FoundSet>,
    ) -> Value {
        if self.reads_empty(table, record, field) {
            work::read();
            return Value::empty();
        }
        self.open_value(table, record, field, rep, found)
    }

    /// [`Database::value_in`] of a value known not to be hidden; what an
    /// unstored calculation reads is still checked.
    pub(crate) fn open_value(
        &self,
        table: u32,
        record: usize,
        field: u32,
        rep: u32,
        found: Option<FoundSet>,
    ) -> Value {
        work::read();
        // Another file's field is that file's to evaluate, as the account
        // logged in there.
        if let Some(db) = self.foreign(table) {
            if db.field_access(table, field) == fmp12::security::NO_ACCESS
                || db.access.hidden.contains(&(table, record))
            {
                return Value::empty();
            }
            return db.value_in(table, record, field, rep, found);
        }
        let found = found.filter(|f| f.table == table);
        let Some(t) = self.table(table) else {
            return Value::empty();
        };
        let Some(f) = t.field(field) else {
            return Value::empty();
        };
        if rep == 0 || rep > repetitions(f) {
            return Value::empty();
        }
        if f.kind == FieldKind::Summary {
            // ponytail: O(n) per call, O(n²) for a running summary over
            // every record of a found set.
            return match found {
                Some(fs) => summary_at(self, table, field, record, fs.records, fs.sort),
                None => {
                    let all: Vec<usize> = (0..t.records.len()).collect();
                    summary_at(self, table, field, record, &all, &[])
                }
            };
        }
        // A stored calculation's result is read from the record (CAL-03
        // §2.2); an unstored one is evaluated.
        if let Some(src) = &f.calc
            && !self.holds(table, record, field)
        {
            // The calculation's own access decides, not that of the fields
            // it reads (FileMaker 26); one the record would keep is the
            // same for every account.
            let _calc = access::ForCalc::enter();
            let _file =
                (!self.full_access() && self.is_stored(table, field)).then(access::ForFile::enter);
            if f.def.store_options().skip_if_refs_empty()
                && self.refs_all_empty(table, record, field, rep)
            {
                return Value::empty();
            }
            let scope = Scope {
                found,
                self_value: None,
            };
            let mut ctx = RecordContext::new(self, table, f.context, Some(record), &scope, None);
            ctx.rep = rep;
            return calc::evaluate(src, &mut ctx)
                .map(Value::plain)
                .unwrap_or_else(|_| Value::text("?"));
        }
        self.raw_value(table, record, field, rep)
    }

    /// The typed value of the text a record holds for a field.
    fn raw_value(&self, table: u32, record: usize, field: u32, rep: u32) -> Value {
        let Some((t, f)) = self.table(table).and_then(|t| Some((t, t.field(field)?))) else {
            return Value::empty();
        };
        let raw = t
            .raw(record, rep_key(field, rep))
            .map_or("", |s| s.as_str());
        if f.data_type == DataType::Container {
            return container_value(t, raw);
        }
        typed_in(raw, f.data_type, &self.locale)
    }

    /// The text to store for `v` in repetition `rep` of a field: for a
    /// container field given a file, the file joins the table's container
    /// store (once per distinct content, as FileMaker keeps it) and the
    /// text refers to it; anything else as [`stored_text`].
    pub fn store_value(&mut self, table: u32, field: u32, v: &Value) -> String {
        let loc = self.locale.clone();
        let Some(t) = self.tables.iter_mut().find(|t| t.id == table) else {
            return stored_text(v, &loc);
        };
        let container = t
            .field(field)
            .is_some_and(|f| f.data_type == DataType::Container);
        match v {
            Value::Container(c) if container && c.path.is_empty() && !c.data.is_empty() => {
                use fmp12::containers::Storage;
                let storage = t.field(field).and_then(|f| f.def.external_storage());
                let s = if let Some(Storage::Secure { fewer_folders }) = storage {
                    Stored::new_secure(
                        &c.name,
                        table,
                        fewer_folders,
                        self.encrypted_at_rest,
                        c.data.clone(),
                    )
                    .unwrap_or_else(|| Stored::new(&c.name, c.data.clone()))
                } else if storage == Some(Storage::Open) {
                    // ponytail: FileMaker's default folder ("Table/Field/");
                    // a folder calculation of the field is not evaluated.
                    let fname = t.field(field).map(|f| f.name.clone()).unwrap_or_default();
                    let dir = format!("{}/{}/", t.name, fname);
                    let file = external_name(t, &dir, &c.name, &c.data);
                    Stored::new_open(&c.name, &file, &dir, c.data.clone())
                } else {
                    Stored::new(&c.name, c.data.clone())
                };
                let hash = s.hash();
                let id = match t.containers.iter().find(|(_, o)| o.hash() == hash) {
                    Some((id, _)) => *id,
                    None => {
                        // ponytail: a store id freed by FileMaker above the
                        // highest one kept may be handed out again.
                        let id = t.containers.keys().max().map_or(1, |m| m + 1);
                        t.containers.insert(id, s);
                        id
                    }
                };
                fmstore::containers::Value::Entry(id).text()
            }
            Value::Container(c) if container => c.path.clone(),
            _ => stored_text(v, &loc),
        }
    }

    /// The text stored when the user types `typed` into value key `key`
    /// (`rep_key`) of `table` and leaves it (LAY-03 v1.11 §2.11.1). Under
    /// the file's settings a complete value is kept as typed (V57); a date
    /// with a one- or two-digit year or none is completed and the whole
    /// value written again in the file's form; a timestamp without a time
    /// is refused. Under the system's settings the value is read in the
    /// system's form and written in the file's (V59). With date-order
    /// byte 6–255 a date stores nothing and a timestamp its time after a
    /// space; under the file's settings both are refused (V62). Text that
    /// does not read is kept.
    pub fn entered_text(&self, table: u32, key: u32, typed: &str) -> Result<String, Refusal> {
        use cal15::text as ct;
        let kept = Ok(typed.to_string());
        let dt = self
            .table(table)
            .and_then(|t| t.field(fmp12::schema::split_rep_key(key).0))
            .map(|f| f.data_type);
        let Some(dt @ (DataType::Date | DataType::Time | DataType::Timestamp)) = dt else {
            return kept;
        };
        if typed.trim().is_empty() {
            return kept;
        }
        let loc = &self.locale;
        let system = calc::functions::use_system_formats().0;
        let ctx = calc::value::cal_ctx(if system {
            fmlocale::system_locale()
        } else {
            self.file_locale()
        });
        let parsed = match dt {
            DataType::Date => ct::parse_date(typed, &ctx).map(|(s, _)| Value::Date(s)),
            DataType::Time => {
                ct::parse_time(typed, &ctx).map(|(us, _)| Value::Time(calc::value::seconds(us)))
            }
            _ => ct::parse_timestamp(typed, &ctx)
                .map(|us| Value::Timestamp(calc::value::seconds(us))),
        };
        // The examples are 12/25/2013 11:09:03 PM, in the file's form
        // under the file's settings, the system's under the system's (V64).
        let day = calc::value::day_number(2013, 12, 25);
        let date = typed.trim().split(char::is_whitespace).next().unwrap_or("");
        let date_only = date.len() == typed.trim().len() && ct::parse_date(typed, &ctx).is_some();
        if dt == DataType::Timestamp && (date_only || !system && loc.no_dates) {
            let ts = Value::Timestamp(calc::value::make_ts(
                day,
                &calc::num::int(23 * 3600 + 9 * 60 + 3),
            ));
            let example = if system {
                format::apply_stored(&fmp12::formats::Format::new_default(), &ts, None, loc)
                    .map_or_else(|| stored_text(&ts, loc), |x| x.0)
            } else if loc.no_dates {
                format!(" {}", stored_text(&ts, loc))
            } else {
                stored_text(&ts, loc)
            };
            return Err(Refusal::Timestamp(example));
        }
        if system {
            return Ok(match parsed {
                Some(v) if loc.no_dates && dt == DataType::Timestamp => {
                    format!(" {}", stored_text(&v, loc))
                }
                Some(v) => stored_text(&v, loc),
                None => typed.to_string(),
            });
        }
        // A time is kept as typed, out of the clock too (`25:00`, `8:75`:
        // durations, v1.12 §2.11.2 V65), and never written again.
        if dt == DataType::Time {
            return kept;
        }
        if dt == DataType::Date && loc.no_dates {
            return Err(Refusal::Date(stored_text(&Value::Date(day), loc)));
        }
        let groups: Vec<&str> = date
            .split(|c: char| !c.is_ascii_digit())
            .filter(|g| !g.is_empty())
            .collect();
        let year = match (ctx.locale.date_order, groups.as_slice()) {
            (fmlocale::DateOrder::Ymd, [y, _, _]) | (_, [_, _, y]) => *y,
            _ => "",
        };
        match parsed {
            Some(v) if year.len() < 3 => Ok(stored_text(&v, loc)),
            // A 3-digit year is that year, written with four digits
            // (`1/2/203` → `1/2/0203`, v1.12 V65).
            Some(_) if year.len() == 3 => {
                let lead = typed.len() - typed.trim_start().len();
                let at = if ctx.locale.date_order == fmlocale::DateOrder::Ymd {
                    date.find(year)
                } else {
                    date.rfind(year)
                };
                let mut s = typed.to_string();
                s.insert(lead + at.unwrap_or(0), '0');
                Ok(s)
            }
            _ => kept,
        }
    }

    /// The stored text of repetition `rep` of a normal field, as the
    /// record keeps it; `None` for other fields.
    pub fn stored_rep(&self, table: u32, record: usize, field: u32, rep: u32) -> Option<&str> {
        let t = self.table(table)?;
        if t.field(field)?.kind != FieldKind::Normal {
            return None;
        }
        t.raw(record, rep_key(field, rep)).map(String::as_str)
    }

    /// Insert Picture / Insert File: stores `data` named `name` in a
    /// container field's repetition.
    pub fn insert_file(
        &mut self,
        table: u32,
        record: usize,
        field: u32,
        rep: u32,
        name: &str,
        data: Vec<u8>,
    ) {
        let v = Value::Container(calc::value::Container {
            name: name.to_string(),
            data,
            ..Default::default()
        });
        let text = self.store_value(table, field, &v);
        self.set_values(table, record, &[(rep_key(field, rep), text)]);
    }
}

impl Database {
    /// Auto-complete using previously entered values: the distinct values
    /// of `field` in `table` that start with `prefix` (ignoring case),
    /// sorted, `prefix` itself excluded.
    // ponytail: scans every record; read the field's index if tables get large.
    pub fn completions(&self, table: u32, field: u32, prefix: &str) -> Vec<String> {
        let p = prefix.to_lowercase();
        let n = self.table(table).map_or(0, |t| t.records.len());
        let mut v: Vec<String> = (0..n)
            .filter_map(|r| self.shown_value(table, r, field, 1, None))
            .map(|v| v.to_text())
            .filter(|s| {
                let l = s.to_lowercase();
                !p.is_empty() && l.starts_with(&p) && l != p
            })
            .collect();
        v.sort_by_key(|s| s.to_lowercase());
        v.dedup_by_key(|s| s.to_lowercase());
        v
    }

    /// Insert › From Index: the distinct non-empty values of `field` of
    /// `table`, in the order of the field's index (a text field's
    /// collation key in its index language, REC-03c; other types by
    /// value), values with equal keys in text order.
    pub fn index_values(&self, table: u32, field: u32) -> Vec<String> {
        let n = self.table(table).map_or(0, |t| t.records.len());
        let lang = find::text_language(self, table, field);
        let mut v: Vec<(Value, String)> = (0..n)
            .filter_map(|r| self.shown_value(table, r, field, 1, None))
            .map(|v| {
                let t = v.to_text();
                (v, t)
            })
            .filter(|(_, t)| !t.is_empty())
            .collect();
        v.sort_by(|(a, x), (b, y)| {
            match lang {
                Some(l) => calc::collate::primary(l, x).cmp(&calc::collate::primary(l, y)),
                None => calc::eval::compare(a, b),
            }
            .then_with(|| x.cmp(y))
        });
        let mut out: Vec<String> = v.into_iter().map(|(_, t)| t).collect();
        out.dedup();
        out
    }

    /// Values of value list `id`: custom values, or the distinct values of
    /// its field (the values stored, sorted by the first or the second
    /// field). To show them: none of a list, field or record the account
    /// has no access to.
    pub fn value_list_values(&self, id: u32) -> Vec<String> {
        if self.value_list_access(id) == fmp12::security::NO_ACCESS {
            return Vec::new();
        }
        self.list_items(id, None, true)
    }

    /// Every value of value list `id`, whatever the account sees
    /// (validation, sort orders, calculations); a list of related values only
    /// takes the records related to `record` (occurrence, record index),
    /// none without it. SCH-06's `ValueListItems`
    /// (`fmstore::valuelists::items_of`) over the records in memory.
    pub fn value_list_values_from(&self, id: u32, record: Option<(u32, usize)>) -> Vec<String> {
        let _file = access::ForFile::enter();
        self.list_items(id, record, false)
    }

    fn list_items(&self, id: u32, record: Option<(u32, usize)>, shown: bool) -> Vec<String> {
        let view = ValueListView {
            db: self,
            record,
            shown,
        };
        let lists = fmstore::valuelists::ValueListFile::value_lists(&view);
        let Some(l) = lists.get(&id) else {
            return Vec::new();
        };
        fmstore::valuelists::items_of(&view, l, 0)
    }

    /// What fields showing value list `id` display for their stored values
    /// when the list shows only its second field's values: stored value
    /// (first field) → second field's value, from the same record. `None`
    /// for any other list.
    pub fn value_list_labels(&self, id: u32) -> Option<BTreeMap<String, String>> {
        let vl = self.value_lists.iter().find(|v| v.id == id)?;
        let fmp12::valuelists::Source::Field {
            to,
            field,
            second: Some((_, second)),
            second_only: true,
            ..
        } = &vl.source
        else {
            return None;
        };
        // ponytail: the second field is read from the same record (as in
        // `value_list_values_from`).
        let t = self.table_of(*to)?;
        let mut out = BTreeMap::new();
        if self.value_list_access(id) == fmp12::security::NO_ACCESS {
            return None;
        }
        for r in 0..t.records.len() {
            if !self.can_see(t.id, r, *field) || !self.can_see(t.id, r, *second) {
                continue;
            }
            let v = self.value(t.id, r, *field).to_text();
            if !v.is_empty() {
                out.entry(v)
                    .or_insert_with(|| self.value(t.id, r, *second).to_text());
            }
        }
        Some(out)
    }

    /// Evaluates calculation source text for `record` of `table`, from
    /// occurrence `to` (Data Viewer style).
    pub fn eval_source(&self, src: &str, table: u32, to: u32, record: Option<usize>) -> Value {
        self.eval_source_in(src, table, to, record, &Scope::default())
            .unwrap_or_else(|_| Value::text("?"))
    }

    /// Like [`Database::eval_source`], in a window's found set and with
    /// `Self` ([`Scope`]), and the error FileMaker would report.
    pub fn eval_source_in(
        &self,
        src: &str,
        table: u32,
        to: u32,
        record: Option<usize>,
        scope: &Scope,
    ) -> Result<Value, calc::EvalError> {
        let mut ctx = RecordContext::new(self, table, to, record, scope, None);
        calc::evaluate(src, &mut ctx)
    }

    /// A layout object's calculation where `Self` is the object's value:
    /// conditional formatting, "hide object when", tooltips.
    /// `found`: the window's found set (GetSummary, `Get ( RecordNumber )`).
    pub fn eval_with_self(
        &self,
        tokens: &[u8],
        table: u32,
        to: u32,
        record: Option<usize>,
        self_value: &Value,
        found: Option<FoundSet>,
    ) -> Value {
        let scope = Scope {
            found,
            self_value: Some(self_value.clone()),
        };
        self.eval_tokens_scoped(tokens, table, to, record, &scope, None)
            .unwrap_or_else(|_| Value::text("?"))
    }

    /// Evaluates a calculation stored as a token stream (layout labels,
    /// script parameters…) for `record` of `table`, from occurrence `to`.
    pub fn eval_tokens(&self, tokens: &[u8], table: u32, to: u32, record: Option<usize>) -> Value {
        self.eval_tokens_in(tokens, table, to, record, None)
            .unwrap_or_else(|_| Value::text("?"))
    }

    /// Like [`Database::eval_tokens`], with a script's variables and `Get`
    /// flags (`env`), and the error FileMaker would report.
    pub fn eval_tokens_in(
        &self,
        tokens: &[u8],
        table: u32,
        to: u32,
        record: Option<usize>,
        env: Option<&mut dyn Env>,
    ) -> Result<Value, calc::EvalError> {
        self.eval_tokens_scoped(tokens, table, to, record, &Scope::default(), env)
    }

    /// The general form of the token evaluations: in a window's found set
    /// and with `Self` ([`Scope`]), with a script's variables and flags.
    pub fn eval_tokens_scoped(
        &self,
        tokens: &[u8],
        table: u32,
        to: u32,
        record: Option<usize>,
        scope: &Scope,
        env: Option<&mut dyn Env>,
    ) -> Result<Value, calc::EvalError> {
        let src = self.calc_source(tokens, to)?;
        let mut ctx = RecordContext::new(self, table, to, record, scope, env);
        calc::evaluate(&src, &mut ctx)
    }

    /// The source of a calculation stored as a token stream, in context
    /// occurrence `to`.
    pub fn calc_source(&self, tokens: &[u8], to: u32) -> Result<String, calc::EvalError> {
        let mut schema: Vec<_> = self.tables.iter().map(Table::schema).collect();
        schema.extend(self.external_schema());
        let names = EvalNames {
            tables: &schema,
            tos: &self.occurrences,
            customs: self
                .custom_functions
                .list
                .iter()
                .map(|f| (f.id, f.name.clone()))
                .collect(),
        };
        fmp12::calc::decompile(tokens, to, &names)
            .map_err(|e| calc::EvalError::new(calc::error::code::GENERIC, e.to_string()))
    }

    /// New Record with FileMaker's auto-enter options applied (creation
    /// stamps, serial numbers, auto-enter calculations). Returns its index.
    pub fn new_record(&mut self, table: u32) -> Option<usize> {
        self.new_record_with(table, true)
    }

    /// A copy with one more, empty record in `table` (no auto-enter), which
    /// may be another file's; and that record.
    pub fn with_blank_record(&self, table: u32) -> Option<(Self, usize)> {
        let mut db = self.clone();
        let holder = match fmp12::graph::external_source(table) {
            Some(s) => std::sync::Arc::make_mut(db.external.get_mut(&s)?.as_mut().ok()?),
            None => &mut db,
        };
        let r = (holder.tables.iter_mut())
            .find(|t| t.id == table)?
            .new_record();
        Some((db, r))
    }

    /// New record; `auto` = false skips auto-enter, lookups and stamps
    /// (Open Transaction [Skip auto-enter options]). Privileges still apply.
    pub fn new_record_with(&mut self, table: u32, auto: bool) -> Option<usize> {
        if !self.can(Action::Create, table, None) {
            self.access.denied = Some(RECORD_DENIED);
            return None;
        }
        if self.foreign(table).is_some() {
            return self.new_foreign(table, None, auto);
        }
        let ti = self.tables.iter().position(|t| t.id == table)?;
        let r = self.tables[ti].new_record();
        self.hold(table, r);
        if auto {
            self.assign_serials(table, r, When::Create);
            let fields = self.tables[ti].fields.clone();
            for f in &fields {
                if let Some(v) = self.auto_value(table, r, f, true) {
                    self.tables[ti].records[r].values.insert(f.id, v);
                }
            }
            self.apply_lookups(table, r, None);
            self.touch(table, r);
        }
        self.settle(table, r);
        Some(r)
    }

    /// Duplicate Record: a new record (auto-enter applied) with the values
    /// of `record`, except the auto-entered ones (serials on creation,
    /// stamps, auto-enter calculations), which stay those of the new
    /// record. A serial on commit keeps the copied value until the commit
    /// replaces it (REC-06 §2.1, N07–N08). Returns its index.
    pub fn duplicate_record(&mut self, table: u32, record: usize) -> Option<usize> {
        // The copy could be one the account may view.
        if !self.can(Action::View, table, Some(record)) {
            self.access.denied = Some(RECORD_DENIED);
            return None;
        }
        let from = self.table(table)?.records.get(record)?;
        if self.origin_of(table).is_some() {
            return self.new_foreign(table, Some(record), true);
        }
        // REC-01 v1.1: the copy keeps the modification count (`FC`).
        let (src, mods) = (from.values.clone(), from.modifications);
        let r = self.new_record(table)?;
        let t = self.tables.iter_mut().find(|t| t.id == table)?;
        let auto: Vec<u32> = t
            .fields
            .iter()
            .filter(|f| {
                f.def.store_options().serial_on_create()
                    || f.def.auto_stamp().is_some()
                    || f.def.auto_calculation()
            })
            .map(|f| f.id)
            .collect();
        t.records[r]
            .values
            .extend(src.into_iter().filter(|(f, _)| !auto.contains(f)));
        t.records[r].modifications = mods;
        // Its stored calculations follow its own values.
        self.settle(table, r);
        Some(r)
    }

    /// Sets field values of a record as data entry does: lookups whose
    /// match field changed copy their value again, then modification
    /// stamps are applied.
    pub fn set_values(&mut self, table: u32, record: usize, values: &[(u32, String)]) {
        self.set_values_with(table, record, values, true);
    }

    /// [`Self::set_values`]; `auto` = false skips lookups, auto-enter
    /// calculations and modification stamps (privileges still apply).
    pub fn set_values_with(
        &mut self,
        table: u32,
        record: usize,
        values: &[(u32, String)],
        auto: bool,
    ) {
        let keys: Vec<u32> = values.iter().map(|(f, _)| *f).collect();
        if self.refuse_edit(table, record, &keys) {
            return;
        }
        if self.foreign(table).is_some() {
            return self.set_foreign(table, record, values, auto);
        }
        let Some(ti) = self.tables.iter().position(|t| t.id == table) else {
            return;
        };
        // Global fields keep one value for the table, records or not.
        let t = &mut self.tables[ti];
        let (globals, values): (Vec<_>, Vec<_>) = values.iter().partition(|(f, _)| t.is_global(*f));
        for (f, v) in globals {
            t.globals.insert(*f, v.clone());
            refit(&mut t.global_styles, *f, v);
        }
        let Some(rec) = t.records.get_mut(record) else {
            return;
        };
        for (f, v) in &values {
            rec.values.insert(*f, v.clone());
            refit(&mut rec.styles, *f, v);
        }
        let mut changed: Vec<u32> = values.iter().map(|(f, _)| *f).collect();
        if changed.is_empty() {
            return;
        }
        if auto {
            // What lookups, auto-enter and stamps change too.
            let before = rec.calc_basis.map(|_| rec.values.clone());
            self.apply_lookups(table, record, Some(&changed));
            self.reevaluate_auto(table, record, &changed);
            self.touch(table, record);
            if let Some(before) = before
                && let Some(after) = self.table(table).and_then(|t| t.records.get(record))
            {
                changed.extend(stored::changed_keys(&before, &after.values));
            }
        }
        self.recalc(table, record, &changed);
    }

    /// Auto-enter calculations that use a changed field evaluate again, as
    /// in FileMaker: into an empty field, or over its value when "Do not
    /// replace existing value" is unticked.
    // A field is "used" when the formula references it (CAL-03
    // `references`, custom function bodies included).
    // ponytail: matched by name, so a same-named related field counts too;
    // one pass, no cascade.
    fn reevaluate_auto(&mut self, table: u32, record: usize, changed: &[u32]) {
        let Some(t) = self.table(table) else {
            return;
        };
        let names: Vec<String> = changed
            .iter()
            .filter_map(|c| t.field(split_rep_key(*c).0))
            .map(|f| f.name.to_lowercase())
            .collect();
        let custom = |n: &str| {
            let f = self.custom_functions.by_name.get(&n.to_lowercase())?;
            Some((f.params.clone(), f.formula.clone()))
        };
        let empty = |f: &Field| {
            t.records
                .get(record)
                .is_none_or(|r| r.values.get(&f.id).is_none_or(|v| v.is_empty()))
        };
        let updates: Vec<(u32, String)> = t
            .fields
            .iter()
            .filter(|f| !changed.contains(&f.id))
            .filter(|f| {
                f.auto_calc.as_ref().is_some_and(|s| {
                    calc::parser::references(s, &custom)
                        .iter()
                        .any(|(_, n)| names.contains(&n.to_lowercase()))
                })
            })
            .filter(|f| f.def.auto_overwrite() || empty(f))
            .filter_map(|f| Some((f.id, self.auto_calc_value(table, record, f)?)))
            .collect();
        if let Some(r) = self
            .tables
            .iter_mut()
            .find(|t| t.id == table)
            .and_then(|t| t.records.get_mut(record))
        {
            r.values.extend(updates);
        }
    }

    /// Relookup Field Contents: the lookups matching on `field` copy their
    /// value again in each of `records`; records that change get their
    /// modification stamps.
    pub fn relookup(&mut self, table: u32, records: &[usize], field: u32) {
        for &r in records {
            if !self.can(Action::Edit, table, Some(r)) {
                self.access.denied = Some(RECORD_DENIED);
                continue;
            }
            let values = |db: &Self| {
                db.table(table)
                    .and_then(|t| t.records.get(r))
                    .map(|x| x.values.clone())
            };
            let before = values(self);
            self.apply_lookups(table, r, Some(&[field]));
            if before != values(self) {
                self.touch(table, r);
                let after = values(self).unwrap_or_default();
                let keys = stored::changed_keys(&before.unwrap_or_default(), &after);
                self.recalc(table, r, &keys);
            }
        }
    }

    /// Copies the looked-up values of a record: every lookup (`changed` =
    /// `None`, a new record) or those whose first relationship matches on
    /// a field of `changed`, as FileMaker does when a match field changes.
    pub fn apply_lookups(&mut self, table: u32, record: usize, changed: Option<&[u32]>) {
        use fmp12::schema::NoMatch;
        let Some(ti) = self.tables.iter().position(|t| t.id == table) else {
            return;
        };
        let fields = self.tables[ti].fields.clone();
        for f in &fields {
            let Some(l) = f.def.lookup() else {
                continue;
            };
            let Some(hops) = self.path(l.context, l.from) else {
                continue;
            };
            let Some(&(a, _, i)) = hops.first() else {
                continue;
            };
            let rel = &self.relationships[i];
            // Match fields on this record's side of the first relationship.
            let keys: Vec<u32> = rel
                .predicates
                .iter()
                .map(|p| {
                    if rel.left == a {
                        p.left_field
                    } else {
                        p.right_field
                    }
                })
                .collect();
            if changed.is_some_and(|c| !keys.iter().any(|k| c.contains(k))) {
                continue;
            }
            let Some(src) = self.table_of(l.from).map(|t| t.id) else {
                continue;
            };
            // No lookup through or from a field the account may not view;
            // records it may not view are skipped (Claris help, « Editing
            // record access privileges »).
            if self.field_access(src, l.field) == fmp12::security::NO_ACCESS
                || !hops.iter().all(|h| self.follows(&self.relationships[h.2]))
            {
                continue;
            }
            let found = self.related(l.context, record, l.from);
            let value = match found.first() {
                Some(&r) => Some(self.stored(src, r, l.field)),
                None => match &l.no_match {
                    NoMatch::DontCopy => None,
                    NoMatch::Constant(c) => Some(c.clone()),
                    NoMatch::Lower | NoMatch::Higher => self
                        .nearest(&hops, record, l.no_match == NoMatch::Lower)
                        .map(|r| self.stored(src, r, l.field)),
                },
            };
            if let Some(v) = value.filter(|v| !v.is_empty() || l.copy_empty)
                && let Some(rec) = self.tables[ti].records.get_mut(record)
            {
                rec.values.insert(f.id, v);
            }
        }
    }

    /// A field's value as stored: the text of a normal field, the result
    /// of a calculation in the file's formats; empty where the account may
    /// not see it.
    fn stored(&self, table: u32, record: usize, field: u32) -> String {
        if self.hides(table, record, field) {
            return String::new();
        }
        let Some(t) = self.table(table) else {
            return String::new();
        };
        match t.field(field) {
            Some(f) if f.kind == FieldKind::Normal => {
                t.raw(record, field).cloned().unwrap_or_default()
            }
            _ => stored_text(&self.value(table, record, field), &self.locale),
        }
    }

    /// "Copy next lower / higher value", LookupNext: the record through one
    /// relationship whose match value is closest below (above) this
    /// record's, on the first match field; the first created of several.
    /// ponytail: one hop and the first predicate only.
    fn nearest(&self, hops: &[(u32, u32, usize)], record: usize, lower: bool) -> Option<usize> {
        let [(a, b, i)] = hops else {
            return None;
        };
        let rel = &self.relationships[*i];
        if !self.follows(rel) {
            return None;
        }
        let p = rel.predicates.first()?;
        let (fa, fb) = if rel.left == *a {
            (p.left_field, p.right_field)
        } else {
            (p.right_field, p.left_field)
        };
        let (ta, tb) = (self.table_of(*a)?.id, self.table_of(*b)?);
        let key = self.value(ta, record, fa);
        if key.is_empty() {
            return None;
        }
        let mut best: Option<(Value, usize)> = None;
        for j in 0..tb.records.len() {
            if self.hides(tb.id, j, fb) {
                continue;
            }
            let v = self.value(tb.id, j, fb);
            let side = calc::eval::compare(&v, &key);
            let ok = if lower {
                side == std::cmp::Ordering::Less
            } else {
                side == std::cmp::Ordering::Greater
            };
            if v.is_empty() || !ok {
                continue;
            }
            let better = best.as_ref().is_none_or(|(b, _)| {
                let c = calc::eval::compare(&v, b);
                if lower {
                    c == std::cmp::Ordering::Greater
                } else {
                    c == std::cmp::Ordering::Less
                }
            });
            if better {
                best = Some((v, j));
            }
        }
        best.map(|(_, j)| j)
    }

    /// [`Self::delete_records`] for one record.
    pub fn delete_record(&mut self, table: u32, record: usize) -> Vec<(u32, u32)> {
        self.delete_records(table, &[record])
    }

    /// Deletes `records` of `table` and, as FileMaker does, the records
    /// related through relationships set to delete them (and so on). One
    /// the account may not delete stays. Returns the deleted records as
    /// (table, record id).
    pub fn delete_records(&mut self, table: u32, records: &[usize]) -> Vec<(u32, u32)> {
        if self.foreign(table).is_some() {
            // One at a time: that file's cascades move, or take, the others.
            let ids: Vec<u32> = self.table(table).map_or_else(Vec::new, |t| {
                let of = records.iter().filter_map(|&r| t.records.get(r));
                of.map(|r| r.id).collect()
            });
            let mut gone = Vec::new();
            for id in ids {
                let at = |t: &Table| t.records.iter().position(|r| r.id == id);
                if let Some(r) = self.table(table).and_then(at) {
                    gone.extend(self.delete_one_foreign(table, r));
                }
            }
            return gone;
        }
        let n = self.table(table).map_or(0, |t| t.records.len());
        let records: Vec<usize> = records.iter().copied().filter(|&r| r < n).collect();
        self.remove_records(table, &records, true)
            .into_iter()
            .map(|(t, _, id)| (t, id))
            .collect()
    }

    /// [`Self::delete_records`] for one record of another file's table.
    fn delete_one_foreign(&mut self, table: u32, record: usize) -> Vec<(u32, u32)> {
        if !self.can(Action::Delete, table, Some(record)) {
            self.access.denied = Some(RECORD_DENIED);
            return Vec::new();
        }
        // Refused where a relationship of this file would delete its
        // records too: the two files could not be saved as one.
        let _file = access::ForFile::enter();
        let cascades = self.relationships.iter().any(|rel| {
            [
                (rel.left, rel.right, rel.right_cascade_delete()),
                (rel.right, rel.left, rel.left_cascade_delete()),
            ]
            .into_iter()
            .any(|(a, b, delete)| {
                delete
                    && self.table_of(a).is_some_and(|x| x.id == table)
                    && !self.hop(a, &[record], b, rel).is_empty()
            })
        });
        if cascades {
            self.access.denied = Some(RECORD_DENIED);
            return Vec::new();
        }
        self.delete_foreign(table, record)
    }

    /// Those of `records` (indexes) of `table` the account may delete, with
    /// every record their relationships delete too: one it may not delete
    /// keeps its parent (FileMaker 26: 200, nothing deleted).
    pub fn deletable(&self, table: u32, records: &[usize]) -> Vec<usize> {
        let may = |t: u32, r: usize| self.can(Action::Delete, t, Some(r));
        let mut out: Vec<usize> = records.iter().copied().filter(|&r| may(table, r)).collect();
        if self.full_access() || self.foreign(table).is_some() {
            return out;
        }
        let free = |rs: &[usize]| {
            let doomed = self.doomed(table, rs, true);
            // The first ones are `rs`.
            doomed
                .iter()
                .skip(rs.len())
                .all(|&(t, r, _)| self.may(Action::Delete, t, Some(r)))
        };
        if !free(&out) {
            out.retain(|&r| free(&[r]));
        }
        out
    }

    /// Removes `records` (indexes) of `table`, with `cascade` also the
    /// records their relationships delete, and so on. A cascade keeps the
    /// records that are not [`Self::deletable`] ([`Self::last_denied`]);
    /// without it (a new record reverted, Truncate Table) the account's
    /// privileges are the caller's to check. Returns each record removed
    /// as (table, index it had, record id).
    pub fn remove_records(
        &mut self,
        table: u32,
        records: &[usize],
        cascade: bool,
    ) -> Vec<(u32, usize, u32)> {
        let gone = self.take_records(table, records, cascade);
        gone.into_iter().map(|(t, r, x)| (t, r, x.id)).collect()
    }

    /// [`Self::remove_records`], giving the records themselves, for
    /// [`Self::restore_records`].
    pub fn take_records(
        &mut self,
        table: u32,
        records: &[usize],
        cascade: bool,
    ) -> Vec<(u32, usize, Record)> {
        let may;
        let records = if cascade && !self.full_access() {
            may = self.deletable(table, records);
            if may.len() < records.len() {
                self.access.denied = Some(RECORD_DENIED);
            }
            &may
        } else {
            records
        };
        let gone = self.doomed(table, records, cascade);
        let mut at: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
        for &(t, r, id) in &gone {
            at.entry(t).or_default().insert(r);
            self.access.open.remove(&(t, id));
        }
        let mut taken: BTreeMap<(u32, usize), Record> = BTreeMap::new();
        for t in self.tables.iter_mut() {
            if let Some(del) = at.get(&t.id) {
                let (id, mut n) = (t.id, 0);
                t.records.retain_mut(|r| {
                    n += 1;
                    let goes = del.contains(&(n - 1));
                    if goes {
                        taken.insert((id, n - 1), std::mem::take(r));
                    }
                    !goes
                });
            }
        }
        gone.into_iter()
            .filter_map(|(t, r, _)| Some((t, r, taken.remove(&(t, r))?)))
            .collect()
    }

    /// What [`Self::remove_records`] removes: `records`, then the others.
    fn doomed(&self, table: u32, records: &[usize], cascade: bool) -> Vec<(u32, usize, u32)> {
        let mut gone: Vec<(u32, usize, u32)> = Vec::new();
        let mut at: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
        let mut add = |gone: &mut Vec<(u32, usize, u32)>, t: &Table, r: usize| {
            if let Some(rec) = t.records.get(r)
                && at.entry(t.id).or_default().insert(r)
            {
                gone.push((t.id, r, rec.id));
            }
        };
        if let Some(t) = self.tables.iter().find(|t| t.id == table) {
            for &r in records {
                add(&mut gone, t, r);
            }
        }
        // Nothing moves until the end: indexes stay good while following.
        // The records found last are followed together, one pass over a
        // related table for all of them.
        let _file = access::ForFile::enter();
        let mut done = 0;
        while cascade && done < gone.len() {
            let mut last: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
            for &(t, r, _) in &gone[done..] {
                last.entry(t).or_default().push(r);
            }
            done = gone.len();
            for rel in &self.relationships {
                for (a, b, delete) in [
                    (rel.left, rel.right, rel.right_cascade_delete()),
                    (rel.right, rel.left, rel.left_cascade_delete()),
                ] {
                    let from = self.table_of(a).and_then(|x| last.get(&x.id));
                    let Some(from) = from.filter(|_| delete) else {
                        continue;
                    };
                    // Another file's records stay (docs/GAPS.md).
                    let Some(tb) = self.table_of(b).filter(|t| self.foreign(t.id).is_none()) else {
                        continue;
                    };
                    for j in self.hop(a, from, b, rel) {
                        add(&mut gone, tb, j);
                    }
                }
            }
        }
        gone
    }

    /// Puts records [`Self::take_records`] gave back into `table`, at their
    /// place: a table's records are in the order of their ids. One whose id
    /// is there is left as it is.
    pub fn restore_records(&mut self, table: u32, records: Vec<Record>) {
        let Some(t) = self.tables.iter_mut().find(|t| t.id == table) else {
            return;
        };
        let there: BTreeSet<u32> = t.records.iter().map(|r| r.id).collect();
        let back = records.into_iter().filter(|r| !there.contains(&r.id));
        t.records.extend(back);
        t.records.sort_by_key(|r| r.id);
    }

    /// REC-06 §2.1, with `fmstore`'s rule ([`fmstore::records::serials`]):
    /// the fields serialised at `when` (on creation: a new or duplicated
    /// record; on commit: the commit of a new record) take their next
    /// value, replacing a copied one, and the next value advances by
    /// `SerialIncrement`. It never goes back: a revert or a delete gives
    /// no number back. The file gets it at the next save (`0C`).
    pub fn assign_serials(&mut self, table: u32, record: usize, when: When) {
        let Some(t) = self.tables.iter_mut().find(|t| t.id == table) else {
            return;
        };
        let Some(rec) = t.records.get_mut(record) else {
            return;
        };
        if when == When::Commit {
            self.access.open.remove(&(table, rec.id));
        }
        let mut fields: Vec<fmstore::records::AutoField> = t
            .fields
            .iter()
            .filter(|f| f.kind == FieldKind::Normal && f.def.auto_serial() && !f.def.global())
            .filter_map(|f| {
                Some(fmstore::records::AutoField {
                    id: u16::try_from(f.id).ok()?,
                    options: f.def.store_options(),
                    side: fmstore::fields::SideKeys {
                        next_serial: Some(f.def.serial_next.clone()),
                        ..Default::default()
                    },
                })
            })
            .collect();
        if fields.is_empty() {
            return;
        }
        let mut values = fmstore::record::Record::default();
        fmstore::records::serials(&mut values, &mut fields, when);
        for a in fields {
            if let (Some(next), Some(f)) = (
                a.side.next_serial,
                t.fields.iter_mut().find(|f| f.id == u32::from(a.id)),
            ) {
                f.def.serial_next = next;
            }
        }
        for (f, reps) in values.fields {
            for (r, v) in reps {
                rec.values.insert(rep_key(u32::from(f), u32::from(r)), v);
            }
        }
    }

    /// Changes to an existing record were committed: its modification
    /// count goes up (the commit that creates a record does not count;
    /// callers skip it).
    pub fn commit_record(&mut self, table: u32, record: usize) {
        self.release(table, record);
        if let Some(r) = self
            .tables
            .iter_mut()
            .find(|t| t.id == table)
            .and_then(|t| t.records.get_mut(record))
        {
            r.modifications += 1;
        }
    }

    /// Applies modification stamps after a record changed.
    pub fn touch(&mut self, table: u32, record: usize) {
        let Some(ti) = self.tables.iter().position(|t| t.id == table) else {
            return;
        };
        let fields = self.tables[ti].fields.clone();
        for f in fields.iter().filter(|f| {
            f.def
                .auto_stamp()
                .is_some_and(|s| (s as u8) >= fmp12::schema::AutoStamp::ModificationDate as u8)
        }) {
            if let Some(v) = self.auto_value(table, record, f, false) {
                self.tables[ti].records[record].values.insert(f.id, v);
            }
        }
    }

    fn auto_value(&self, table: u32, record: usize, f: &Field, creating: bool) -> Option<String> {
        use fmp12::schema::AutoStamp::*;
        let now = |what: &str| {
            let v = self.eval_source(&format!("Get ( {what} )"), table, f.context, Some(record));
            stored_text(&v, &self.locale)
        };
        if let Some(stamp) = f.def.auto_stamp() {
            let is_creation = (stamp as u8) < ModificationDate as u8;
            if is_creation != creating {
                return None;
            }
            return Some(match stamp {
                CreationDate | ModificationDate => now("CurrentDate"),
                CreationTime | ModificationTime => now("CurrentTime"),
                CreationTimestamp | ModificationTimestamp => now("CurrentTimestamp"),
                CreationName | ModificationName | CreationAccountName | ModificationAccountName => {
                    self.session()
                        .map_or("Admin", |s| s.account_name())
                        .to_string()
                }
            });
        }
        if !creating {
            return None;
        }
        self.auto_calc_value(table, record, f)
    }

    /// The auto-enter calculation of `f` for `record`; `Self` is the
    /// field's current value.
    fn auto_calc_value(&self, table: u32, record: usize, f: &Field) -> Option<String> {
        let src = f.auto_calc.as_ref()?;
        let _file = access::ForFile::enter();
        let scope = Scope {
            found: None,
            self_value: Some(self.value(table, record, f.id)),
        };
        let v = self
            .eval_source_in(src, table, f.context, Some(record), &scope)
            .unwrap_or_else(|_| Value::text("?"));
        // In the file's form, as a script sets it (LAY-03 v1.11 §2.11.1).
        Some(stored_text(&v, &self.locale))
    }

    /// Checks a record against its fields' validation options, as FileMaker
    /// does when the record is committed. Returns the failing fields.
    pub fn validate(&self, table: u32, record: usize) -> Vec<Invalid> {
        self.validate_with(table, record, true, None)
    }

    /// [`Database::validate`] for a record a script changed (Set Field…,
    /// then a commit): FileMaker 26 only checks not empty, unique, existing
    /// and calculations then; value lists, ranges and maximum characters
    /// are checked on data entry only (whatever "validate always" says).
    /// The first failing field (by field id) is the error FileMaker reports.
    pub fn validate_script(&self, table: u32, record: usize) -> Vec<Invalid> {
        self.validate_with(table, record, false, None)
    }

    /// [`Database::validate`] with [`Database::known`] kept up to date.
    pub(crate) fn validate_known(&self, table: u32, record: usize, k: &Known) -> Vec<Invalid> {
        self.validate_with(table, record, true, Some(k))
    }

    /// What validating many records of `table` one after the other needs,
    /// read once.
    pub(crate) fn known(&self, table: u32) -> Known {
        use fmp12::valuelists::Source;
        let mut k = Known::default();
        let Some(t) = self.table(table) else {
            return k;
        };
        for f in t.fields.iter().filter(|f| f.kind == FieldKind::Normal) {
            let v = f.def.validation();
            if v.unique || v.existing {
                let n = k.values.entry(f.id).or_default();
                for s in t.records.iter().filter_map(|r| r.values.get(&f.id)) {
                    *n.entry(s.to_ascii_lowercase()).or_default() += 1;
                }
            }
            // ponytail: a list of this very table's values follows the
            // records written, so it is read again for each.
            let fixed = |id: &u32| {
                let of = self.value_lists.iter().find(|l| l.id == *id);
                of.is_some_and(|l| match &l.source {
                    Source::Custom(_) | Source::External { .. } => true,
                    Source::Field { to, .. } => self.table_of(*to).is_some_and(|x| x.id != table),
                    _ => false,
                })
            };
            if let Some(vl) = f.def.validation_value_list().filter(fixed) {
                let items = self.value_list_values_from(vl, None);
                let lower = items.iter().map(|s| s.to_ascii_lowercase()).collect();
                k.lists.insert(vl, lower);
            }
        }
        k
    }

    fn validate_with(
        &self,
        table: u32,
        record: usize,
        entry: bool,
        known: Option<&Known>,
    ) -> Vec<Invalid> {
        // Its own file checks it ([`Database::validate_foreign`]).
        if self.foreign(table).is_some() {
            return Vec::new();
        }
        let Some(t) = self.table(table) else {
            return Vec::new();
        };
        let _file = access::ForFile::enter();
        let mut out = Vec::new();
        for f in &t.fields {
            if f.kind != FieldKind::Normal {
                continue;
            }
            let v = f.def.validation();
            let raw = t.records.get(record).and_then(|r| r.values.get(&f.id));
            let text = raw.map_or("", |s| s.as_str());
            if let Some(rule) = self.failed_rule(t, f, record, text, entry, known) {
                out.push(Invalid {
                    field: f.id,
                    rule,
                    can_override: v.allow_override,
                    always: v.always,
                });
            }
        }
        out
    }

    /// The first validation rule `text` (the stored value of field `f` in
    /// `record`) fails, in the order of FileMaker's Field Options dialog:
    /// strict data type, not empty, unique, existing, value list, range,
    /// calculation, maximum characters. Empty values only fail "not empty".
    /// Without `entry`, only the rules a script's commit
    /// checks ([`Database::validate_script`]).
    fn failed_rule(
        &self,
        t: &Table,
        f: &Field,
        record: usize,
        text: &str,
        entry: bool,
        known: Option<&Known>,
    ) -> Option<Rule> {
        let v = f.def.validation();
        let typed = typed_in(text, f.data_type, &self.locale);
        let set = !text.trim().is_empty();
        let same = |o: &Record| {
            o.values
                .get(&f.id)
                .is_some_and(|x| x.eq_ignore_ascii_case(text))
        };
        // Whether another record holds the value (this one does).
        let elsewhere = || match known.and_then(|k| k.values.get(&f.id)) {
            Some(n) => n.get(&text.to_ascii_lowercase()).is_some_and(|n| *n > 1),
            None => {
                let mut others = t.records.iter().enumerate().filter(|(i, _)| *i != record);
                others.any(|(_, o)| {
                    work::read();
                    same(o)
                })
            }
        };
        let in_range = |(lo, hi): &(String, String)| {
            // Typed values compare by type, text fields as text.
            let bound = |s: &str| typed_in(s, f.data_type, &self.locale);
            calc::eval::compare(&typed, &bound(lo)).is_ge()
                && calc::eval::compare(&typed, &bound(hi)).is_le()
        };
        // In turn: a rule reading the whole table is not looked at when an
        // earlier one fails, nor on an empty value (FileMaker 26).
        let fails = |rule: Rule| match rule {
            Rule::NotEmpty => v.not_empty && !set,
            _ if !set => false,
            Rule::Numeric => v.strict_numeric && calc::value::text_to_num(text).is_none(),
            Rule::Date => v.strict_four_digit_year && !four_digit_date(text, &typed),
            Rule::Time => {
                v.strict_time
                    && !match &typed {
                        Value::Time(s) => time_of_day(s),
                        _ => calc::value::parse_time(text).is_some_and(|s| time_of_day(&s)),
                    }
            }
            Rule::Unique => v.unique && elsewhere(),
            Rule::Existing => v.existing && !elsewhere(),
            Rule::ValueList => f.def.validation_value_list().is_some_and(|vl| {
                match known.and_then(|k| k.lists.get(&vl)) {
                    Some(items) => !items.contains(&text.to_ascii_lowercase()),
                    None => !self
                        .value_list_values_from(vl, None)
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(text)),
                }
            }),
            Rule::Range => f.range.as_ref().is_some_and(|r| !in_range(r)),
            Rule::Calculation => f.validation_calc.as_ref().is_some_and(|src| {
                let scope = Scope {
                    found: None,
                    self_value: Some(typed.clone()),
                };
                !self
                    .eval_source_in(src, t.id, f.context, Some(record), &scope)
                    .is_ok_and(|r| r.truth())
            }),
            Rule::MaxChars => f
                .def
                .max_size()
                .is_some_and(|n| text.chars().count() > n as usize),
        };
        [
            Rule::Numeric,
            Rule::Date,
            Rule::Time,
            Rule::NotEmpty,
            Rule::Unique,
            Rule::Existing,
            Rule::ValueList,
            Rule::Range,
            Rule::Calculation,
            Rule::MaxChars,
        ]
        .into_iter()
        .filter(|r| entry || !matches!(r, Rule::ValueList | Rule::Range | Rule::MaxChars))
        .find(|r| fails(*r))
    }

    /// The custom message of a field's validation ("Display custom message
    /// if validation fails"), evaluated for `record`; `None` without one.
    pub fn validation_message(&self, table: u32, record: usize, field: u32) -> Option<String> {
        if let Some(o) = self.origin_of(table) {
            return o.message(table, record, field);
        }
        let f = self.table(table)?.field(field)?;
        if !f.def.validation().custom_message || f.def.message.is_empty() {
            return None;
        }
        Some(
            self.eval_source(&f.def.message, table, f.context, Some(record))
                .to_text(),
        )
    }

    fn to_named(&self, name: &str) -> Option<&fmp12::graph::TableOccurrence> {
        self.occurrences
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(name))
    }

    /// Records related to record `record` of table occurrence `from`, seen
    /// through table occurrence `to` (following the shortest relationship
    /// path), in the relationship's sort order when it has one.
    pub fn related(&self, from: u32, record: usize, to: u32) -> Vec<usize> {
        let Some(hops) = self.path(from, to) else {
            return Vec::new();
        };
        let mut set = vec![record];
        for &(a, b, i) in &hops {
            set = self.hop(a, &set, b, &self.relationships[i]);
        }
        if let (Some(&(_, b, i)), Some(t)) = (hops.last(), self.table_of(to)) {
            let r = &self.relationships[i];
            let keys = if r.right == b {
                &r.right_sort
            } else {
                &r.left_sort
            };
            let keys: Vec<(u32, Order)> = keys
                .iter()
                .map(|k| {
                    let o = if k.descending {
                        Order::Descending
                    } else {
                        Order::Ascending
                    };
                    (k.field, o)
                })
                .collect();
            if !keys.is_empty() {
                sort(self, t.id, &mut set, &keys);
            }
        }
        set
    }

    /// The record a reference to occurrence `to` stands for, seen from
    /// `record` of `from`: that record itself for its own occurrence, else
    /// the active portal row's, else the first related one. Reading and
    /// writing a field use the same one.
    /// 🔸 An occurrence of the same table without a relationship stands for
    /// `record` itself.
    pub fn field_record(&self, from: u32, record: usize, to: u32) -> Option<usize> {
        let table = |o| self.table_of(o).map(|t| t.id);
        if from == to || (table(from) == table(to) && !self.is_related(from, to)) {
            return Some(record);
        }
        let v = self.related(from, record, to);
        self.windows.portal_row_in(to, &v)
    }

    /// Keeps the related records `rows` a portal shows, in its order: its
    /// filter when it is on, its sort.
    pub fn filter_portal(&self, o: &fmp12::layouts::LayoutObject, to: u32, rows: &mut Vec<usize>) {
        let Some(t) = self.table_of(to).map(|t| t.id) else {
            return;
        };
        if o.portal_flags & fmp12::layouts::portal_flags::FILTER != 0
            && let Some(f) = &o.portal_filter
        {
            match self.calc_source(f, to) {
                Ok(src) => rows.retain(|&r| self.eval_source(&src, t, to, Some(r)).truth()),
                // Not readable: `?` for each, which is no.
                Err(_) => rows.retain(|_| Value::text("?").truth()),
            }
        }
        if !o.portal_sort.is_empty() {
            let keys: Vec<(u32, Order)> = o
                .portal_sort
                .iter()
                .map(|k| {
                    let o = if k.descending {
                        Order::Descending
                    } else {
                        Order::Ascending
                    };
                    (k.field, o)
                })
                .collect();
            sort(self, t, rows, &keys);
        }
    }

    /// Whether a relationship path leads from occurrence `from` to `to`.
    pub fn is_related(&self, from: u32, to: u32) -> bool {
        from != to && self.path(from, to).is_some()
    }

    /// The relationship joining `from` to `to` directly when it allows
    /// creating `to`'s records through it; none toward another file's
    /// table that is only read.
    pub fn creates_related(&self, from: u32, to: u32) -> Option<&fmp12::graph::Relationship> {
        if self.write_error(to).is_some() {
            return None;
        }
        self.relationships.iter().find(|r| {
            r.left == from && r.right == to && r.right_cascade_create()
                || r.right == from && r.left == to && r.left_cascade_create()
        })
    }

    /// Whether the `=` match fields on `to`'s side of the relationship
    /// creating its records can take a value (APP-07 §2.3: a calculation
    /// cannot). False when no relationship creates `to`'s records.
    pub fn related_keys_settable(&self, from: u32, to: u32) -> bool {
        let (Some(rel), Some(t)) = (self.creates_related(from, to), self.table_of(to)) else {
            return false;
        };
        rel.predicates
            .iter()
            .filter(|p| p.op == fmp12::graph::JoinOp::Equal)
            .map(|p| {
                if rel.left == from {
                    p.right_field
                } else {
                    p.left_field
                }
            })
            .all(|f| t.field(f).is_some_and(|f| f.kind == FieldKind::Normal))
    }

    /// A record of `to`'s table created through a relationship that allows
    /// it, related to `record` of `from`: each `=` match field takes the
    /// record's value, as FileMaker does when data is entered in a
    /// portal's last row. `None` when the relationship does not allow it
    /// or a match value is empty. ponytail: one relationship between the
    /// two occurrences, not a longer path. `auto` as in
    /// [`Self::new_record_with`].
    pub fn new_related_record(
        &mut self,
        from: u32,
        record: usize,
        to: u32,
        auto: bool,
    ) -> Option<usize> {
        if !self.related_keys_settable(from, to) {
            return None;
        }
        let rel = self.creates_related(from, to)?.clone();
        let (ta, tb) = (self.table_of(from)?.id, self.table_of(to)?.id);
        let forward = rel.left == from;
        let keys: Vec<(u32, String)> = rel
            .predicates
            .iter()
            .filter(|p| p.op == fmp12::graph::JoinOp::Equal)
            .map(|p| {
                let (a, b) = if forward {
                    (p.left_field, p.right_field)
                } else {
                    (p.right_field, p.left_field)
                };
                (b, self.stored(ta, record, a))
            })
            .collect();
        if keys.is_empty() || keys.iter().any(|k| k.1.is_empty()) {
            return None;
        }
        self.access.denied = None;
        let r = self.new_record_with(tb, auto)?;
        self.set_values_with(tb, r, &keys, auto);
        // No record without its match values.
        if self.access.denied.is_some() {
            self.drop_new(tb, r);
            return None;
        }
        Some(r)
    }

    /// Drops record `record` of `table`, just made: the table's last one.
    pub fn drop_new(&mut self, table: u32, record: usize) {
        if self.foreign(table).is_some() {
            self.drop_new_foreign(table, record);
        } else if let Some(t) = self.tables.iter_mut().find(|t| t.id == table) {
            t.records.truncate(record);
        }
    }

    /// The relationships from occurrence `from` to `to`: (a, b, index in
    /// `relationships`) per hop. `None` when they are not related.
    fn path(&self, from: u32, to: u32) -> Option<Vec<(u32, u32, usize)>> {
        // Breadth-first search over the relationship graph.
        let mut prev: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(a) = queue.pop_front() {
            if a == to {
                break;
            }
            for (i, r) in self.relationships.iter().enumerate() {
                let b = if r.left == a {
                    r.right
                } else if r.right == a {
                    r.left
                } else {
                    continue;
                };
                if b != from && !prev.contains_key(&b) {
                    prev.insert(b, (a, i));
                    queue.push_back(b);
                }
            }
        }
        let mut hops = Vec::new();
        let mut cur = to;
        while cur != from {
            let &(a, i) = prev.get(&cur)?;
            hops.push((a, cur, i));
            cur = a;
        }
        hops.reverse();
        Some(hops)
    }

    fn hop(
        &self,
        a: u32,
        records: &[usize],
        b: u32,
        rel: &fmp12::graph::Relationship,
    ) -> Vec<usize> {
        let (Some(ta), Some(tb)) = (self.table_of(a), self.table_of(b)) else {
            return Vec::new();
        };
        if !self.follows(rel) {
            return Vec::new();
        }
        let forward = rel.left == a;
        let fields = |p: &fmp12::graph::Predicate| {
            if forward {
                (p.left_field, p.right_field)
            } else {
                (p.right_field, p.left_field)
            }
        };
        // REC-02 §2.5: a global on the other side holds for every record
        // there, whatever its value (and this side's), like ×.
        let always = |p: &fmp12::graph::Predicate| {
            p.op == fmp12::graph::JoinOp::Cartesian || tb.is_global(fields(p).1)
        };
        // This side's values once per record, not once per candidate; a
        // global being typed in the app counts with its value before.
        let key = |r: usize, f: u32| match ta.held_globals.get(&f) {
            Some(v) => ta
                .field(f)
                .map_or_else(Value::empty, |x| typed_in(v, x.data_type, &self.locale)),
            None => self.value(ta.id, r, f),
        };
        let sources: Vec<Vec<Value>> = records
            .iter()
            .map(|&r| rel.predicates.iter().map(|p| key(r, fields(p).0)).collect())
            .filter(|vals: &Vec<Value>| {
                // An empty key matches nothing (except through ×).
                rel.predicates
                    .iter()
                    .zip(vals)
                    .all(|(p, v)| always(p) || !v.to_text().is_empty())
            })
            .collect();
        if sources.is_empty() {
            return Vec::new();
        }
        // From many records, also the keys of an « = » in order: a candidate is
        // looked up, not compared with each. Only keys that compare alike.
        let equal = |p: &fmp12::graph::Predicate| p.op == fmp12::graph::JoinOp::Equal && !always(p);
        let k = rel.predicates.iter().position(equal);
        let index = k.filter(|_| sources.len() > 1).and_then(|k| {
            let keys = sources.iter().enumerate();
            let mut keys: Vec<(Value, usize)> = keys
                .flat_map(|(i, vals)| key_lines(&vals[k]).into_iter().map(move |l| (l, i)))
                .collect();
            let text = keys.iter().all(|(v, _)| textual(v));
            if !text && !keys.iter().all(|(v, _)| numeric(v)) {
                return None;
            }
            keys.sort_by(|a, b| calc::eval::compare(&a.0, &b.0));
            Some((k, text, keys))
        });
        // A first `=` match field picks the candidates through its index.
        let proposed = rel
            .predicates
            .iter()
            .position(|p| p.op == fmp12::graph::JoinOp::Equal && !always(p))
            .and_then(|k| {
                let f = fields(&rel.predicates[k]).1;
                self.proposed(tb, f, sources.iter().map(|v| &v[k]))
            });
        // The match fields can be viewed ([`Self::follows`]); records that
        // cannot are taken out at the end.
        let value = |j: usize, f: u32| self.open_value(tb.id, j, f, 1, None);
        let mut out: Vec<usize> = proposed
            .unwrap_or_else(|| (0..tb.records.len()).collect())
            .into_iter()
            .filter(|&j| {
                // The other side's values once per candidate.
                let mut theirs: Vec<Option<Value>> = vec![None; rel.predicates.len()];
                let mut some: Option<Vec<usize>> = None;
                if let Some((k, text, keys)) = &index {
                    let v = value(j, fields(&rel.predicates[*k]).1);
                    let mut ls = key_lines(&v);
                    ls.retain(|l| !l.is_empty());
                    if *text || ls.iter().all(numeric) {
                        let of = |l: &Value| {
                            let at = keys.partition_point(|s| calc::eval::compare(&s.0, l).is_lt());
                            let n = keys[at..]
                                .partition_point(|s| calc::eval::compare(&s.0, l).is_eq());
                            &keys[at..at + n]
                        };
                        some = Some(ls.iter().flat_map(of).map(|s| s.1).collect());
                    }
                    theirs[*k] = Some(v);
                }
                let mut holds = |vals: &Vec<Value>| {
                    rel.predicates.iter().enumerate().all(|(k, p)| {
                        if always(p) {
                            return true;
                        }
                        let vb = theirs[k].get_or_insert_with(|| value(j, fields(p).1));
                        // The predicate reads left op right.
                        let (l, r) = if forward {
                            (&vals[k], &*vb)
                        } else {
                            (&*vb, &vals[k])
                        };
                        joins(p.op, l, r)
                    })
                };
                match some {
                    Some(s) => s.into_iter().any(|i| holds(&sources[i])),
                    None => sources.iter().any(holds),
                }
            })
            .collect();
        self.retain_viewable(tb.id, &mut out);
        out
    }
}

fn textual(v: &Value) -> bool {
    matches!(
        v.plain_ref(),
        Value::Text(_) | Value::Json { .. } | Value::Styled { .. }
    )
}

fn numeric(v: &Value) -> bool {
    matches!(v.plain_ref(), Value::Number(_))
}

/// Converts text stored in a file with the given formats to a typed value:
/// FileMaker stores `14/07/2025` in a French file, `7/14/2025` in an
/// English one.
/// Formats a value the way FileMaker stores it in this file's formats
/// (`2/1/2026 2:13:33 PM` in an English file, `01/02/2026 14:35:26` in a
/// French one). Dates and timestamps are written in the form they are
/// produced in, the file locale's (its header's order, leading zeros and
/// 12-hour form), and keep it (LAY-03 v1.10 §2.11, V56). A timestamp
/// omits zero seconds; a time keeps them and has no AM/PM text, even in a
/// 12-hour file (`8:30:00`, `20:15:00`; v1.11 §2.11.1, V58–V60). With
/// date-order byte 6–255 a date is written empty and a timestamp as its
/// time only (`1:45 PM`, V62).
pub fn stored_text(v: &Value, loc: &fmp12::schema::Locale) -> String {
    let el = format::elements(loc);
    match v {
        Value::Date(_) if loc.no_dates => String::new(),
        Value::Timestamp(t) if loc.no_dates => cal15::Value::Time {
            micros: calc::value::micros(t).rem_euclid(86_400_000_000),
            twelve_hour: true,
            hour_only: false,
        }
        .to_text(el),
        Value::Date(_) | Value::Timestamp(_) | Value::Time(_) => calc::value::to_cal(v).to_text(el),
        Value::Number(_) if loc.decimal != '.' => {
            v.to_text().replace('.', &loc.decimal.to_string())
        }
        _ => v.to_text(),
    }
}

/// File name for `data` in folder `dir` of open external storage: its own
/// name, or `name_1.ext`, `name_2.ext`… when another file has it (as
/// FileMaker Pro 26 names a second red.png red_1.png).
fn external_name(t: &Table, dir: &str, name: &str, data: &[u8]) -> String {
    let taken = |f: &str| {
        t.containers.values().any(|s| {
            s.external().is_some_and(|x| {
                x.dir == dir
                    && x.file.eq_ignore_ascii_case(f)
                    && s.external_data.as_deref() != Some(data)
            })
        })
    };
    // REC-08 v1.3 §2.5 (H06): `p_1.png`.
    fmstore::containers::free_name(name, taken)
}

/// Number of repetitions of a field (1 for a non-repeating one).
pub fn repetitions(f: &Field) -> u32 {
    (f.def.max_repetitions() as u32).max(1)
}

/// A container field's stored text as a value (REC-08 §2.2): the file it
/// refers to in the table's store, or the path of a file stored by
/// reference.
// ponytail: referenced files are not read (no bytes, picture or MD5).
fn container_value(t: &Table, raw: &str) -> Value {
    use fmstore::containers::Value as Rec;
    if raw.is_empty() {
        return Value::empty();
    }
    let entry = match Rec::parse(raw) {
        Some(Rec::Entry(id)) => t.containers.get(&id),
        _ => None,
    };
    let c = match entry {
        Some(s) => calc::value::Container {
            name: s.name.clone(),
            data: s.data().to_vec(),
            path: String::new(),
            remote: remote_text(s),
        },
        None => calc::value::Container {
            path: raw.to_string(),
            ..Default::default()
        },
    };
    Value::Container(c)
}

/// `GetAsText` of a file in open external storage (REC-08 §2.6, the form
/// of `fmstore::containers::get_as_text`, which reads a saved file):
/// `remote:<name>¶[size:<w>,<h>¶]<TAG>:<folder><file>`; empty for any
/// other storage (secure storage is not in the spec).
fn remote_text(s: &Stored) -> String {
    use fmstore::containers::{SIZE, swap_case};
    let (Some(x), Some(tag)) = (s.external(), s.tag()) else {
        return String::new();
    };
    if x.storage != fmp12::containers::Storage::Open {
        return String::new();
    }
    let size = match s.streams.get(&SIZE).map(Vec::as_slice) {
        Some(&[a, b, c, d]) => format!(
            "size:{},{}\r",
            u16::from_be_bytes([a, b]),
            u16::from_be_bytes([c, d])
        ),
        _ => String::new(),
    };
    let tag = String::from_utf8_lossy(&swap_case(tag)).into_owned();
    format!("remote:{}\r{size}{tag}:{}{}", s.name, x.dir, x.file)
}

pub fn typed_in(raw: &str, dt: DataType, loc: &fmp12::schema::Locale) -> Value {
    // Date-order byte 6–255 (LAY-03 v1.12 V68): a timestamp stored as its
    // time alone (` 1:45 PM`) reads as that time on 1/1/0001; one stored
    // earlier with its date gives `?`.
    // V70, V74: a date (or a timestamp with its date) stored earlier no
    // longer reads as one: `?` as a date, its stored text as text.
    let unread = || Value::Shown {
        value: Box::new(Value::text("?")),
        text: raw.to_string(),
    };
    if dt == DataType::Timestamp && loc.no_dates && !raw.trim().is_empty() {
        return calc::value::parse_time(&to_us(raw, DataType::Time, loc))
            .map_or_else(unread, |t| Value::Timestamp(calc::value::make_ts(1, &t)));
    }
    if dt == DataType::Date && loc.no_dates && !raw.trim().is_empty() {
        return unread();
    }
    typed(&to_us(raw, dt, loc), dt)
}

/// Rewrites a stored value from the file's formats into the US formats
/// `typed` reads (M/D/Y dates, `.` decimal point, AM/PM).
fn to_us(raw: &str, dt: DataType, loc: &fmp12::schema::Locale) -> String {
    use fmp12::schema::DateOrder;
    let date = |d: &str| {
        let g: Vec<&str> = d
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .collect();
        match (loc.date_order, g.as_slice()) {
            (DateOrder::Dmy, [d, m, y]) => format!("{m}/{d}/{y}"),
            (DateOrder::Ymd, [y, m, d]) => format!("{m}/{d}/{y}"),
            _ => d.to_string(),
        }
    };
    let time = |t: &str| {
        let t = t.trim();
        for (suffix, us) in [(&loc.am, "AM"), (&loc.pm, "PM")] {
            let s = suffix.trim();
            if let Some(rest) = t.strip_suffix(s).filter(|_| !s.is_empty()) {
                return format!("{} {us}", rest.trim_end());
            }
        }
        t.to_string()
    };
    match dt {
        DataType::Number if loc.decimal != '.' => raw
            .chars()
            .filter(|c| *c != '.')
            .map(|c| if c == loc.decimal { '.' } else { c })
            .collect(),
        DataType::Date => date(raw),
        DataType::Time => time(raw),
        DataType::Timestamp => match raw.trim().split_once(' ') {
            Some((d, t)) => format!("{} {}", date(d), time(t)),
            None => date(raw),
        },
        _ => raw.to_string(),
    }
}

/// Converts stored text in US formats to a typed value.
pub fn typed(raw: &str, dt: DataType) -> Value {
    if raw.is_empty() {
        return Value::empty();
    }
    match dt {
        DataType::Number => {
            calc::value::text_to_num(raw).map_or_else(|| Value::text(raw), Value::Number)
        }
        DataType::Date => {
            calc::value::parse_date(raw).map_or_else(|| Value::text(raw), Value::Date)
        }
        DataType::Time => {
            calc::value::parse_time(raw).map_or_else(|| Value::text(raw), Value::Time)
        }
        DataType::Timestamp => {
            calc::value::parse_timestamp(raw).map_or_else(|| Value::text(raw), Value::Timestamp)
        }
        _ => Value::text(raw),
    }
}

/// What a running script adds to calculations: its `$local` and `$$global`
/// variables and `Get` flags (ScriptParameter, LastError, FoundCount…).
pub trait Env {
    fn variable(&mut self, name: &str, repetition: usize) -> Value;
    fn set_variable(&mut self, name: &str, repetition: usize, value: Value);
    /// `None` falls back to the calculation engine's built-in flags.
    fn get(&mut self, flag: &str) -> Option<Value>;
    /// [`calc::Context::host_function`]: functions only the window or the
    /// running script can answer (GetLayoutObjectAttribute, persistent data).
    fn host_function(
        &mut self,
        name: &str,
        args: &[Value],
    ) -> Option<Result<Value, calc::EvalError>> {
        let _ = (name, args);
        None
    }
}

/// A window's found set: record indexes of `table` in the order shown, and
/// the fields it is sorted by (empty when unsorted).
#[derive(Debug, Clone, Copy)]
pub struct FoundSet<'a> {
    pub table: u32,
    pub records: &'a [usize],
    pub sort: &'a [u32],
}

/// What a calculation sees besides its record: the window's found set
/// (`None`: every record, unsorted) and `Self` (the value of the field
/// being validated or auto-entered, or of the layout object).
#[derive(Debug, Clone, Default)]
pub struct Scope<'a> {
    pub found: Option<FoundSet<'a>>,
    pub self_value: Option<Value>,
}

/// Evaluation context bound to one record.
struct RecordContext<'a, 'e> {
    db: &'a Database,
    table: u32,
    /// Context table occurrence of the calculation.
    to: u32,
    record: usize,
    /// Repetition of a repeating calculation being evaluated (1 otherwise).
    rep: u32,
    vars: BTreeMap<(String, usize), Value>,
    env: Option<&'e mut dyn Env>,
    found: Option<FoundSet<'a>>,
    self_value: Option<Value>,
    /// Stored calculations of this record still to evaluate in a
    /// recalculation: they read as empty (CAL-03 §2.5).
    pending: Vec<u32>,
}

impl<'a, 'e> RecordContext<'a, 'e> {
    fn new(
        db: &'a Database,
        table: u32,
        to: u32,
        record: Option<usize>,
        scope: &Scope<'a>,
        env: Option<&'e mut dyn Env>,
    ) -> Self {
        RecordContext {
            db,
            table,
            to,
            record: record.unwrap_or(usize::MAX),
            rep: 1,
            vars: BTreeMap::new(),
            env,
            found: scope.found.filter(|f| f.table == table),
            self_value: scope.self_value.clone(),
            pending: Vec::new(),
        }
    }

    /// The found set of this calculation's table, in order.
    fn found_records(&self) -> Vec<usize> {
        match self.found {
            Some(f) => f.records.to_vec(),
            None => (0..self.db.table(self.table).map_or(0, |t| t.records.len())).collect(),
        }
    }

    /// `Get` flags of the window's found set and record.
    fn found_flag(&self, flag: &str) -> Option<Value> {
        let t = self.db.table(self.table)?;
        let pos = || match self.found {
            Some(f) => f.records.iter().position(|r| *r == self.record),
            None => (self.record < t.records.len()).then_some(self.record),
        };
        let count = self.found.map_or(t.records.len(), |f| f.records.len());
        let int = |n: usize| Some(Value::int(n as i64));
        match flag.to_ascii_lowercase().as_str() {
            "foundcount" => int(count),
            "totalrecordcount" => int(t.records.len()),
            "recordnumber" => int(pos().map_or(0, |p| p + 1)),
            "recordid" => int(t.records.get(self.record).map_or(0, |r| r.id as usize)),
            "recordmodificationcount" => int(t
                .records
                .get(self.record)
                .map_or(0, |r| r.modifications as usize)),
            // The privilege set's record access: 2 edit, 1 view, 0 none.
            "recordaccess" => {
                let r = (self.record < t.records.len()).then_some(self.record);
                let can = |a| self.db.may(a, self.table, r);
                int(if can(Action::Edit) {
                    2
                } else {
                    can(Action::View) as usize
                })
            }
            // 0 unsorted, 1 sorted (2, semi-sorted, after records were added).
            "sortstate" => int(self.found.is_some_and(|f| !f.sort.is_empty()) as usize),
            "layoutcount" => int(self.db.layouts.len()),
            // Outside a script.
            "lasterror"
            | "errorcapturestate"
            | "recordopenstate"
            | "recordopencount"
            | "transactionopenstate"
            | "windowmode" => int(0),
            "allowabortstate" => int(1),
            "scriptname" | "scriptparameter" | "scriptresult" | "lasterrordetail"
            | "lasterrorlocation" => Some(Value::empty()),
            _ => None,
        }
    }
}

impl RecordContext<'_, '_> {
    /// (table, records, field, own record) a field reference stands for:
    /// this record, or the related records.
    fn resolve(
        &self,
        table: Option<&str>,
        name: &str,
    ) -> Result<(u32, Vec<usize>, &Field, bool), calc::EvalError> {
        let missing = |what: &str| calc::EvalError::new(102, format!("{what} missing"));
        let (t, records, own) = match table {
            Some(to_name) => {
                let to = self.db.to_named(to_name).ok_or_else(|| missing(to_name))?;
                if to.id == self.to || (self.to == 0 && to.base_table == self.table) {
                    (to.base_table, vec![self.record], true)
                } else {
                    let rel = self.db.related(self.to, self.record, to.id);
                    (to.base_table, rel, false)
                }
            }
            None => (self.table, vec![self.record], true),
        };
        let tbl = self.db.table(t).ok_or_else(|| missing("table"))?;
        let f = tbl.field_by_name(name).ok_or_else(|| missing(name))?;
        Ok((t, records, f, own))
    }

    /// Repetition `repetition` of a field; in repetition n of a repeating
    /// calculation, a plain reference (`repetition` 1) means repetition n
    /// of a repeating field, and nothing for a non-repeating one unless
    /// `extended`.
    // ponytail: an explicit `Field[1]` inside repetition n reads as plain.
    /// The calculation's table, occurrence and record, for [`FrontWindow`].
    fn at(&self) -> (u32, u32, Option<usize>) {
        let r = (self.record != usize::MAX).then_some(self.record);
        (self.table, self.to, r)
    }

    fn rep_value(
        &self,
        table: Option<&str>,
        name: &str,
        repetition: usize,
        extended: bool,
    ) -> Result<Value, calc::EvalError> {
        let (t, records, f, own) = self.resolve(table, name)?;
        if own && self.pending.contains(&f.id) {
            return Ok(Value::empty());
        }
        let rep = match (repetition, self.rep) {
            (1, n) if n > 1 && repetitions(f) > 1 => n,
            (1, n) if n > 1 && !extended => return Ok(Value::empty()),
            (r, _) => r as u32,
        };
        // A related summary field summarizes the related records.
        let found = if own {
            self.found
        } else {
            Some(FoundSet {
                table: t,
                records: &records,
                sort: &[],
            })
        };
        let to = table.filter(|_| !own).and_then(|n| self.db.to_named(n));
        let pick = match to {
            Some(to) => self.db.windows.portal_row_in(to.id, &records),
            None => records.first().copied(),
        };
        let Some(r) = pick.as_ref() else {
            return Ok(Value::empty());
        };
        if self.db.reads_empty(t, *r, f.id) {
            return Ok(Value::empty());
        }
        // CAL-11: a styled text value is styled text (APP-11 §2.4), as
        // the calculation stored it when nothing changed since (v1.2 §2.8).
        if f.data_type == DataType::Text {
            if let Some(v) = self.db.calc_styled(t, *r, rep_key(f.id, rep)) {
                return Ok(v);
            }
            if let Some(s) = self.db.styled_rep(t, *r, f.id, rep) {
                return Ok(self.db.styled_value(&s));
            }
        }
        Ok(self.db.open_value(t, *r, f.id, rep, found))
    }
}

impl calc::Context for RecordContext<'_, '_> {
    /// The LOC-01 preset nearest the file's language (French, German,
    /// Japanese, else en-US).
    fn locale(&self) -> calc::Locale {
        crate::format::elements(&self.db.locale)
    }

    fn custom_function(&self, name: &str) -> Option<std::sync::Arc<calc::CustomFunction>> {
        self.db
            .custom_functions
            .by_name
            .get(&name.to_lowercase())
            .cloned()
    }

    fn field(
        &mut self,
        table: Option<&str>,
        name: &str,
        repetition: usize,
    ) -> Result<Value, calc::EvalError> {
        self.rep_value(table, name, repetition, false)
    }

    fn extended(&mut self, table: Option<&str>, name: &str) -> Result<Value, calc::EvalError> {
        self.rep_value(table, name, 1, true)
    }

    /// The related records' values, or a repeating field's repetitions.
    fn field_values(
        &mut self,
        table: Option<&str>,
        name: &str,
    ) -> Result<Vec<Value>, calc::EvalError> {
        let (t, records, f, own) = self.resolve(table, name)?;
        if own && self.pending.contains(&f.id) {
            return Ok(vec![Value::empty(); repetitions(f) as usize]);
        }
        if own && repetitions(f) > 1 {
            return Ok((1..=repetitions(f))
                .map(|n| self.db.value_rep(t, self.record, f.id, n))
                .collect());
        }
        Ok(records
            .into_iter()
            .map(|r| self.db.value(t, r, f.id))
            .collect())
    }

    fn repetitions(&mut self, table: Option<&str>, name: &str) -> usize {
        self.resolve(table, name)
            .map_or(1, |(_, _, f, _)| repetitions(f) as usize)
    }

    /// An occurrence other than the current one (or another occurrence of
    /// its table when there is none).
    fn is_related(&mut self, table: &str) -> bool {
        self.db
            .to_named(table)
            .is_some_and(|to| !(to.id == self.to || (self.to == 0 && to.base_table == self.table)))
    }

    /// The related records of `table`, or the found set.
    fn record_count(&mut self, table: Option<&str>) -> Result<usize, calc::EvalError> {
        match table {
            Some(t) if self.is_related(t) => {
                let to = self
                    .db
                    .to_named(t)
                    .ok_or_else(|| calc::EvalError::new(106, format!("{t} missing")))?;
                Ok(self.db.related(self.to, self.record, to.id).len())
            }
            _ => Ok(self.found_records().len()),
        }
    }

    fn is_number_field(&mut self, table: Option<&str>, name: &str) -> bool {
        self.resolve(table, name)
            .is_ok_and(|(_, _, f, _)| f.data_type == DataType::Number)
    }

    fn schema(&mut self, file: &str) -> Option<std::sync::Arc<calc::schema::Schema>> {
        // ponytail: only the current file is known; rebuilt on each call.
        (file.is_empty()).then(|| std::sync::Arc::new(self.db.calc_schema("")))
    }

    fn current_occurrence(&mut self) -> Option<String> {
        self.db
            .occurrences
            .iter()
            .find(|o| o.id == self.to)
            .map(|o| o.name.clone())
    }

    fn nth_record(
        &mut self,
        table: Option<&str>,
        name: &str,
        _repetition: usize,
        n: usize,
    ) -> Result<Value, calc::EvalError> {
        // A related field: the n-th related record; otherwise the n-th
        // record of the found set.
        if table.is_some()
            && let Ok((t, records, f, false)) = self.resolve(table, name)
        {
            return Ok(records
                .get(n.wrapping_sub(1))
                .map_or_else(Value::empty, |r| self.db.value(t, *r, f.id)));
        }
        let (t, _, f, _) = self.resolve(table, name)?;
        Ok(self
            .found_records()
            .get(n.wrapping_sub(1))
            .map_or_else(Value::empty, |r| {
                self.db.value_in(t, *r, f.id, 1, self.found)
            }))
    }

    fn denied(&mut self, table: Option<&str>, name: &str, n: Option<usize>) -> bool {
        let Ok((t, records, f, own)) = self.resolve(table, name) else {
            return false;
        };
        let Some(n) = n else {
            return self.db.refuses(t, f.id);
        };
        let at = match own {
            true => self.found_records().get(n.wrapping_sub(1)).copied(),
            false => records.get(n.wrapping_sub(1)).copied(),
        };
        self.db.refuses(t, f.id) || at.is_some_and(|r| self.db.hides(t, r, f.id))
    }

    /// CAL-17 §2.9, LK11, LK15: with no related record, the first record
    /// (in creation order) with the nearest key below or above this
    /// record's; 401 when there is none.
    /// 🔸 Several criteria, another operator and a longer path are not
    /// specified: unavailable.
    fn lookup_next(
        &mut self,
        table: Option<&str>,
        name: &str,
        higher: bool,
    ) -> Result<Value, calc::EvalError> {
        let db = self.db;
        let to = table.and_then(|n| db.to_named(n)).map_or(0, |t| t.id);
        let hops = db.path(self.to, to).unwrap_or_default();
        let one = |&(_, _, i): &(u32, u32, usize)| match &db.relationships[i].predicates[..] {
            [p] => p.op == fmp12::graph::JoinOp::Equal,
            _ => false,
        };
        if hops.len() != 1 || !hops.iter().all(one) {
            return Err(calc::eval::unavailable("LookupNext"));
        }
        let (t, _, f, _) = self.resolve(table, name)?;
        match db.nearest(&hops, self.record, !higher) {
            Some(r) => Ok(db.value(t, r, f.id)),
            None => Err(calc::EvalError::new(401, "no lower or higher key")),
        }
    }

    /// The summary of the found set (break field = summary field), or of
    /// the record's group when the found set is sorted by the break field;
    /// empty otherwise, as in FileMaker.
    fn summary(
        &mut self,
        summary: (Option<&str>, &str),
        break_field: (Option<&str>, &str),
    ) -> Result<Value, calc::EvalError> {
        let t = self
            .db
            .table(self.table)
            .ok_or_else(|| calc::EvalError::new(106, "table missing"))?;
        let field = |n: &str| {
            t.field_by_name(n)
                .map(|f| f.id)
                .ok_or_else(|| calc::EvalError::new(102, format!("field {n} missing")))
        };
        let (sf, bf) = (field(summary.1)?, field(break_field.1)?);
        let found = self.found_records();
        let sort = self.found.map_or(&[][..], |f| f.sort);
        if sf == bf {
            return Ok(summary::summarize_sorted(
                self.db, t.id, sf, &found, &found, sort,
            ));
        }
        let (Some(level), Some(pos)) = (
            sort.iter().position(|f| *f == bf),
            found.iter().position(|r| *r == self.record),
        ) else {
            return Ok(Value::empty());
        };
        let group = summary::groups(self.db, t.id, &found, &sort[..=level])
            .into_iter()
            .find(|g| g.contains(&pos))
            .map_or_else(Vec::new, |g| found[g].to_vec());
        Ok(summary::summarize_sorted(
            self.db, t.id, sf, &group, &found, sort,
        ))
    }

    fn self_value(&mut self) -> Result<Value, calc::EvalError> {
        self.self_value
            .clone()
            .ok_or_else(|| calc::eval::unavailable("Self"))
    }

    /// The found set's record IDs, or the related records' of another
    /// occurrence (CAL-21 v1.1.2 §2.3, R01).
    fn record_ids(&mut self, table: Option<&str>) -> Result<Vec<u64>, calc::EvalError> {
        let related = table
            .filter(|t| self.is_related(t))
            .and_then(|t| self.db.to_named(t));
        let (table, records) = match related {
            Some(to) => (to.base_table, self.db.related(self.to, self.record, to.id)),
            None => (self.table, self.found_records().to_vec()),
        };
        let Some(t) = self.db.table(table) else {
            return Ok(Vec::new());
        };
        Ok(records
            .iter()
            .filter_map(|r| t.records.get(*r).map(|r| r.id as u64))
            .collect())
    }

    fn rows(&mut self, table: &str) -> Result<calc::schema::Rows, calc::EvalError> {
        self.db
            .calc_rows(table)
            .ok_or_else(|| calc::EvalError::new(106, format!("table {table} missing")))
    }

    fn get(&mut self, flag: &str) -> Option<Value> {
        if flag.eq_ignore_ascii_case("CalculationRepetitionNumber") {
            return Some(Value::int(self.rep as i64));
        }
        if let Some(v) = self.env.as_mut().and_then(|e| e.get(flag)) {
            return Some(v);
        }
        if let Some(v) = with_front(self.db, |w| w.get(self.db, self.at(), flag)) {
            return Some(v);
        }
        self.db.account_flag(flag).or_else(|| self.found_flag(flag))
    }

    fn host_function(
        &mut self,
        name: &str,
        args: &[Value],
    ) -> Option<Result<Value, calc::EvalError>> {
        if let Some(r) = self.env.as_mut().and_then(|e| e.host_function(name, args)) {
            return Some(r);
        }
        if let Some(v) = with_front(self.db, |w| w.function(self.db, self.at(), name, args)) {
            return Some(Ok(v));
        }
        // SCH-05 v1.4: every open file's windows, a calculation field too.
        let w = &self.db.windows;
        (name == "WindowNames" && !w.all.is_empty()).then(|| {
            let file = args.first().map(Value::to_text);
            Ok(Value::text(w.names(file.as_deref())))
        })
    }

    fn variable(&mut self, name: &str, repetition: usize) -> Value {
        if let Some(e) = self.env.as_mut() {
            return e.variable(name, repetition);
        }
        self.vars
            .get(&(name.to_string(), repetition))
            .or_else(|| {
                let w = &self.db.windows.globals;
                fmstore::runtime::callstack::variable(w, None, name, repetition as i64)
            })
            .cloned()
            .unwrap_or_else(Value::empty)
    }

    fn set_variable(&mut self, name: &str, repetition: usize, value: Value) {
        if let Some(e) = self.env.as_mut() {
            return e.set_variable(name, repetition, value);
        }
        self.vars.insert((name.to_string(), repetition), value);
    }
}

/// A date (or timestamp) with a four-digit year ("Strict data type: 4-digit
/// year date").
fn four_digit_date(text: &str, typed: &Value) -> bool {
    let date = text.split_whitespace().next().unwrap_or("");
    (matches!(typed, Value::Date(_) | Value::Timestamp(_))
        || calc::value::parse_date(date).is_some())
        && date
            .split(|c: char| !c.is_ascii_digit())
            .any(|p| p.len() == 4)
}

/// A time of day, 0:00:00 to 23:59:59 ("Strict data type: time of day").
fn time_of_day(secs: &calc::num::Num) -> bool {
    let n = |i| calc::num::cmp(secs, &calc::num::int(i));
    n(0).is_ge() && n(86_400).is_lt()
}

/// A failed validation rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    NotEmpty,
    Unique,
    Existing,
    /// Strict data type: numeric only.
    Numeric,
    /// Strict data type: 4-digit year date.
    Date,
    /// Strict data type: time of day.
    Time,
    /// Not a value of the field's "member of value list".
    ValueList,
    /// Outside the field's "in range" bounds.
    Range,
    /// The field's validation calculation is false.
    Calculation,
    /// More characters than the field's maximum.
    MaxChars,
}

impl Rule {
    /// FileMaker's error code (`Get ( LastError )` after a commit fails).
    pub fn code(self) -> u32 {
        match self {
            Rule::Date => 500,
            Rule::Time => 501,
            Rule::Numeric => 502,
            Rule::Range => 503,
            Rule::Unique => 504,
            Rule::Existing => 505,
            Rule::ValueList => 506,
            Rule::Calculation => 507,
            Rule::NotEmpty => 509,
            Rule::MaxChars => 511,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid {
    pub field: u32,
    pub rule: Rule,
    /// The user may accept the value anyway ("Allow user to override").
    pub can_override: bool,
    /// Validated always, not only during data entry: imports and Commit
    /// Records' "skip data entry validation" still check it.
    pub always: bool,
}

/// FileMaker's sort order for one field: ascending or descending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Ascending,
    Descending,
}

/// The database as SCH-06's `ValueListItems` reads a file
/// (`fmstore::valuelists::ValueListFile`): occurrences and fields by the
/// engine's ids, records by index in creation order, the related records
/// of `record` (occurrence, record index).
struct ValueListView<'a> {
    db: &'a Database,
    record: Option<(u32, usize)>,
    /// Only the values the account may see.
    shown: bool,
}

impl fmstore::valuelists::ValueListFile for ValueListView<'_> {
    fn value_lists(&self) -> BTreeMap<u32, fmstore::valuelists::ValueList> {
        use fmp12::valuelists::Source;
        use fmstore::valuelists::{
            BY_SECOND, CUSTOM, FieldRef, RELATED, RESORT_BLOCK, Resort, SECOND_ONLY, ValueList,
            VlDef,
        };
        let r = |(to, f): (u32, u32)| FieldRef::new(to, f);
        self.db
            .value_lists
            .iter()
            .filter_map(|v| {
                let (def, values) = match &v.source {
                    Source::Custom(text) => (
                        VlDef::new(CUSTOM),
                        text.split('\r').map(String::from).collect(),
                    ),
                    // The options as `fmp12::valuelists` reads them (SCH-06
                    // v1.3: all three in byte 2); the ids are the engine's.
                    Source::Field {
                        to,
                        field,
                        second,
                        second_only,
                        sort_by_second,
                        related_from,
                        resort,
                    } => (
                        VlDef {
                            second_options: related_from.map_or(0, |_| RELATED)
                                | if *sort_by_second { BY_SECOND } else { 0 }
                                | if *second_only { SECOND_ONLY } else { 0 },
                            second: second.map(r).unwrap_or_default(),
                            related_from: related_from.unwrap_or(0),
                            resort: resort.map(|language| Resort {
                                block: RESORT_BLOCK,
                                language,
                            }),
                            ..VlDef::field(r((*to, *field)))
                        },
                        Vec::new(),
                    ),
                    // SCH-06 §2.3: the other file's list, read as in that
                    // file (its items, taken by the application).
                    Source::External { source, list } => (
                        VlDef::new(CUSTOM),
                        self.db
                            .external_lists
                            .get(&(*source, *list))
                            .cloned()
                            .unwrap_or_default(),
                    ),
                    Source::Unknown(_) => return None,
                };
                let list = ValueList {
                    id: v.id,
                    name: v.name.clone(),
                    def: Some(def),
                    values,
                    uid: None,
                    meta: Default::default(),
                };
                Some((v.id, list))
            })
            .collect()
    }

    fn field(
        &self,
        occurrence: u32,
        field: u32,
    ) -> Option<(fmstore::fields::DataType, fmstore::index::Lang)> {
        let f = self.db.table_of(occurrence)?.field(field)?;
        let d = f.def.definition();
        let lang = d.options().index_lang().lang();
        Some((
            d.data_type()?,
            lang.unwrap_or(fmstore::index::Lang::Default),
        ))
    }

    fn records(&self, occurrence: u32) -> Vec<fmstore::valuelists::RecordId> {
        let n = self.db.table_of(occurrence).map_or(0, |t| t.records.len());
        (0..n as u64).collect()
    }

    fn value(&self, occurrence: u32, record: fmstore::valuelists::RecordId, field: u32) -> String {
        let Some(t) = self.db.table_of(occurrence) else {
            return String::new();
        };
        let r = record as usize;
        if self.shown && !self.db.can_see(t.id, r, field) {
            return String::new();
        }
        self.db.value(t.id, r, field).to_text()
    }

    fn related(&self, from: u32, occurrence: u32) -> Vec<fmstore::valuelists::RecordId> {
        match self.record {
            Some((to, r)) if to == from => self
                .db
                .related(to, r, occurrence)
                .into_iter()
                .map(|r| r as u64)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Numbers as `Value::to_text` writes them (the running locale's
    /// decimal), dates month first (`M/D/YYYY`).
    fn locale(&self) -> calc::num::NumLocale {
        calc::num::NumLocale {
            month_first: true,
            ..calc::value::cal02_locale(calc::value::current_locale())
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use fmp12::schema::{DateOrder, Locale};

    pub const T: u32 = 130;
    pub const PETS: u32 = 131;
    pub const NAME: u32 = 1;
    pub const AMOUNT: u32 = 2;
    pub const CITY: u32 = 3;
    pub const BORN: u32 = 4;
    pub const NOTE: u32 = 5;

    /// `options` byte 0 = kind, 1 = data type.
    pub fn field(id: u32, name: &str, kind: u8, dt: u8) -> Field {
        let def = fmp12::schema::Field {
            name: name.into(),
            options: vec![kind, dt],
            ..Default::default()
        };
        Field {
            id,
            name: name.into(),
            kind: def.kind(),
            data_type: def.data_type(),
            calc: None,
            auto_calc: None,
            validation_calc: None,
            range: None,
            context: 0,
            def,
        }
    }

    /// LOC-01 v1.4 §2.10: Use System Formats is offered only when the
    /// file's formats differ from the system's.
    #[test]
    fn formats_differ_from_the_system() {
        let mut db = sample();
        let system = fmlocale::system_locale();
        db.locale.elements = Some(system);
        assert!(!db.formats_differ());
        let mut other = system.clone();
        other.currency_symbol = format!("{}x", other.currency_symbol);
        db.locale.elements = Some(Box::leak(Box::new(other)));
        assert!(db.formats_differ());
    }

    /// People (Name, Amount, City, Born, Note) and their Pets, related by name.
    pub fn sample() -> Database {
        let mut t = Table::new(
            T,
            "People",
            vec![
                field(NAME, "Name", 1, 1),
                field(AMOUNT, "Amount", 1, 2),
                field(CITY, "City", 1, 1),
                field(BORN, "Born", 1, 3),
                field(NOTE, "Note", 1, 1),
            ],
        );
        let rows = [
            ["Ada", "10", "Rome", "12/10/1815", "line 1\rline 2"],
            ["Bob \"B\"", "20", "Paris", "", ""],
            ["Cy", "30", "Rome", "", "a,b"],
            ["Di", "40", "Oslo", "", "tab\there"],
            ["Ed", "", "Rome", "", ""],
        ];
        for row in rows {
            let r = t.new_record();
            for (i, v) in row.iter().enumerate() {
                if !v.is_empty() {
                    t.records[r].values.insert(i as u32 + 1, v.to_string());
                }
            }
        }
        let mut pets = Table::new(
            PETS,
            "Pets",
            vec![field(1, "Owner", 1, 1), field(2, "Pet", 1, 1)],
        );
        for (o, p) in [("Ada", "Cat"), ("Ada", "Dog"), ("Cy", "Fish")] {
            let r = pets.new_record();
            pets.records[r].values = [(1, o.to_string()), (2, p.to_string())].into();
        }
        let to = |id: u32, name: &str| fmp12::graph::TableOccurrence {
            id,
            name: name.into(),
            base_table: id,
            ..Default::default()
        };
        Database {
            tables: vec![t, pets],
            occurrences: vec![to(T, "People"), to(PETS, "Pets")],
            relationships: vec![fmp12::graph::Relationship {
                left: T,
                right: PETS,
                predicates: vec![fmp12::graph::Predicate {
                    op: fmp12::graph::JoinOp::Equal,
                    left_field: NAME,
                    right_field: 1,
                }],
                ..Default::default()
            }],
            layouts: vec![],
            themes: vec![],
            value_lists: vec![],
            accounts: vec![],
            access: Default::default(),
            privilege_sets: vec![],
            locale: Locale::default(),
            data_entry: Default::default(),
            custom_functions: Default::default(),
            base_folder: String::new(),
            encrypted_at_rest: false,
            pictures: BTreeMap::new(),
            saved: Default::default(),
            recalc: Default::default(),
            windows: Default::default(),
            external_lists: Default::default(),
            external: Default::default(),
            origin: None,
            joins: Default::default(),
        }
    }

    #[test]
    fn merge_names_spell_references() {
        let db = sample();
        let r = |to, f| fmp12::layouts::merge_ref_text(to, f, to != T);
        let text = format!("Hi <<{}>>, <<{}>> <<Nope>>", r(T, NAME), r(PETS, 1));
        assert_eq!(
            db.merge_names(&text, T),
            "Hi <<Name>>, <<Pets::Owner>> <<Nope>>"
        );
        assert_eq!(db.merge_field(&r(PETS, 1), T), Some((PETS, 1)));
        // LAY-09 v1.2 MF03: typed names stored with U+0001 / U+0002.
        assert_eq!(
            db.merge_stored("Hi <<Name>>, <<Pets::Owner>> <<Nope>> <<$$v>>", T),
            format!("{text} <<$$v>>")
        );
    }

    /// Adds a summary field of `op` over `target` to People; returns its id.
    pub fn summary_field(db: &mut Database, op: fmp12::schema::SummaryOp, target: u32) -> u32 {
        let t = &mut db.tables[0];
        let id = t.fields.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let mut f = field(id, &format!("{op:?}"), 3, 2);
        f.def.summary_raw =
            fmp12::schema::Field::summary_bytes(fmp12::schema::Summary { op, field: target });
        t.fields.push(f);
        id
    }

    /// REC-01 v1.1: a duplicate keeps the modification count (`FC`), so
    /// `Get ( RecordModificationCount )` (CAL-33) reads the same.
    #[test]
    fn duplicate_keeps_the_modification_count() {
        let mut db = sample();
        db.tables[0].records[0].modifications = 3;
        let r = db.duplicate_record(T, 0).unwrap();
        assert_eq!(db.tables[0].records[r].modifications, 3);
        let v = db.eval_source("Get ( RecordModificationCount )", T, T, Some(r));
        assert_eq!(v.to_text(), "3");
    }

    #[test]
    fn stored_text_follows_file_formats() {
        let ts = calc::value::make_ts(
            calc::value::day_number(2026, 2, 1),
            &calc::num::int(14 * 3600 + 5 * 60 + 9),
        );
        let en = Locale::default();
        assert_eq!(
            stored_text(&Value::Timestamp(ts.clone()), &en),
            "2/1/2026 2:05:09 PM"
        );
        // A French file: its locale (and so its dates' form) is French.
        let fr = Locale {
            language: 24,
            date_order: DateOrder::Dmy,
            decimal: ',',
            am: String::new(),
            pm: String::new(),
            ..Locale::default()
        };
        assert_eq!(
            stored_text(&Value::Timestamp(ts), &fr),
            "01/02/2026 14:05:09"
        );
        assert_eq!(
            stored_text(&Value::Number(calc::num::parse("12.75").unwrap()), &fr),
            "12,75"
        );
    }

    /// LAY-03 v1.11 §2.11.1: the stored text of times, timestamps and
    /// dates in the English file `n9` (M-D-Y, 12-hour, ` AM`/` PM`), the
    /// system French.
    #[test]
    fn stored_text_of_dates_and_times() {
        let mut db = sample();
        let t = db.tables.iter_mut().find(|t| t.id == T).unwrap();
        t.fields.extend([
            field(10, "T", 1, 4),
            field(11, "TS", 1, 5),
            field(12, "D", 1, 3),
        ]);
        let (tm, ts, d) = (10, 11, 12);
        let time = |h: i64, m: i64| Value::Time(calc::num::int(h * 3600 + m * 60));
        let jan31 = calc::value::make_ts(
            calc::value::day_number(2024, 1, 31),
            &calc::num::int(13 * 3600 + 45 * 60),
        );
        let dec6 = Value::Date(calc::value::day_number(2026, 12, 6));
        // V58, V60: set by a script (and auto-entered).
        let en = &db.locale;
        assert_eq!(stored_text(&time(8, 30), en), "8:30:00");
        assert_eq!(stored_text(&time(20, 15), en), "20:15:00");
        assert_eq!(
            stored_text(&Value::Timestamp(jan31.clone()), en),
            "1/31/2024 1:45 PM"
        );
        assert_eq!(stored_text(&dec6, en), "12/6/2026");
        let creation = calc::value::make_ts(
            calc::value::day_number(2026, 12, 6),
            &calc::num::int(9 * 3600 + 25 * 60 + 49),
        );
        assert_eq!(
            stored_text(&Value::Timestamp(creation), en),
            "12/6/2026 9:25:49 AM"
        );
        // V57: typed under the file's settings.
        calc::functions::set_use_system_formats(false);
        let year = calc::value::cal_ctx(db.file_locale()).current_year;
        let typed = |f, s: &str| db.entered_text(T, f, s);
        for (f, s) in [
            (tm, "8:30"),
            (tm, "8:30:00 AM"),
            (tm, "8:30:00 am"),
            (tm, "20:15"),
            (tm, "0:00"),
            (d, "06/12/2026"),
            (d, "6-12-2026"),
            (ts, "1/31/2024 1:45 PM"),
            (ts, "1/31/2024 13:45:00"),
            (ts, "1/31/2024 1:45:00 PM"),
            (ts, "1/31/2024 0:00"),
        ] {
            assert_eq!(typed(f, s).as_deref(), Ok(s), "{s}");
        }
        for (f, s, want) in [
            (d, "6/12/26", "6/12/2026".to_string()),
            (d, "1/2/3", "1/2/2003".to_string()),
            (d, "12/6", format!("12/6/{year}")),
            (ts, "1/31/24 1:45:00 PM", "1/31/2024 1:45 PM".to_string()),
        ] {
            assert_eq!(typed(f, s), Ok(want), "{s}");
        }
        assert_eq!(
            typed(ts, "1/31/2024"),
            Err(Refusal::Timestamp("12/25/2013 11:09:03 PM".into()))
        );
        // V59: typed under the system's settings (French: D-M-Y, 24 hours).
        calc::functions::set_use_system_formats(true);
        let typed = |f, s: &str| db.entered_text(T, f, s).unwrap();
        assert_eq!(typed(tm, "8:30"), "8:30:00");
        assert_eq!(typed(tm, "20:15:00"), "20:15:00");
        assert_eq!(typed(ts, "31/01/2024 13:45"), "1/31/2024 1:45 PM");
        assert_eq!(typed(ts, "31/01/24 13:45:00"), "1/31/2024 1:45 PM");
        assert_eq!(typed(d, "06/12/26"), "12/6/2026");
        assert_eq!(typed(d, "6/12/2026"), "12/6/2026");
        // V62: date-order byte 6.
        db.locale.no_dates = true;
        let n96 = &db.locale;
        assert_eq!(stored_text(&dec6, n96), "");
        assert_eq!(stored_text(&Value::Timestamp(jan31), n96), "1:45 PM");
        assert_eq!(db.entered_text(T, d, "06/12/2026").as_deref(), Ok(""));
        assert_eq!(
            db.entered_text(T, ts, "31/01/2024 13:45").as_deref(),
            Ok(" 1:45 PM")
        );
        calc::functions::set_use_system_formats(false);
        assert_eq!(
            db.entered_text(T, d, "6/12/2026"),
            Err(Refusal::Date(String::new()))
        );
        assert_eq!(
            db.entered_text(T, ts, "1/31/2024 1:45 PM"),
            Err(Refusal::Timestamp(" 11:09:03 PM".into()))
        );
        calc::functions::set_use_system_formats(true);
    }

    /// LAY-03 v1.12 §2.11.2 (V64, V65, V68), file `n10` (M-D-Y, 12-hour),
    /// the system French.
    #[test]
    fn entry_details_and_refusals() {
        let mut db = sample();
        let t = db.tables.iter_mut().find(|t| t.id == T).unwrap();
        t.fields.extend([
            field(10, "T", 1, 4),
            field(11, "TS", 1, 5),
            field(12, "D", 1, 3),
        ]);
        let (tm, ts, d) = (10, 11, 12);
        // V64: a timestamp with no time is refused under system settings
        // too, the example in the system's form.
        calc::functions::set_use_system_formats(true);
        assert_eq!(
            db.entered_text(T, ts, "31/01/2024"),
            Err(Refusal::Timestamp("25/12/2013 23:09:03".into()))
        );
        // V65: out-of-range times kept as typed, read as durations; a
        // 3-digit year padded to four digits.
        calc::functions::set_use_system_formats(false);
        let loc = db.locale.clone();
        for (s, n) in [("25:00", 90000), ("24:00", 86400), ("8:75", 33300)] {
            assert_eq!(db.entered_text(T, tm, s).as_deref(), Ok(s));
            let v = typed_in(s, DataType::Time, &loc);
            assert_eq!(v, Value::Time(calc::num::int(n)), "{s}");
        }
        assert_eq!(db.entered_text(T, d, "1/2/203").as_deref(), Ok("1/2/0203"));
        assert_eq!(db.entered_text(T, d, "1/2/0203").as_deref(), Ok("1/2/0203"));
        assert_eq!(
            typed_in("1/2/0203", DataType::Date, &loc),
            Value::Date(calc::value::day_number(203, 1, 2))
        );
        assert_eq!(calc::value::day_number(203, 1, 2), 73780);
        // V68: byte 24 = 6, a timestamp stored as its time alone.
        db.locale.no_dates = true;
        let compile = |s: &str| fmp12::calc::compile(s, 0, &NoNames).unwrap().tokens;
        let tokens = compile(
            "GetAsNumber ( Self ) & \"|\" & Hour ( Self ) & \":\" & Minute ( Self ) & \"|\" & \
             Day ( Self ) & \"|\" & Year ( Self ) & \"|\" & IsEmpty ( Self )",
        );
        for raw in [" 1:45 PM", "1:45 PM"] {
            let v = typed_in(raw, DataType::Timestamp, &db.locale);
            assert_eq!(v, Value::Timestamp(calc::num::int(49500)), "{raw:?}");
            let got = db
                .eval_with_self(&tokens, T, 0, Some(0), &v, None)
                .to_text();
            assert_eq!(got, "49500|13:45|1|1|0", "{raw:?}");
        }
        // V74: it keeps its stored text (its other uses `?`, see
        // stored_text_and_timestamps_with_no_date_order).
        assert_eq!(
            typed_in("1/31/2024 1:45 PM", DataType::Timestamp, &db.locale).to_text(),
            "1/31/2024 1:45 PM"
        );
        calc::functions::set_use_system_formats(true);
    }

    /// Many records followed at once relate to what each relates to alone
    /// (one is compared, many are looked up): numbers, texts, both, several
    /// lines, empty.
    #[test]
    fn hop_from_many_records() {
        use fmp12::graph::JoinOp;
        let numbers = ["1", "2", "2", "", "10", "3"];
        let mixed = ["1", "b", "2\r10", "B", "", "é"];
        let texts = ["a", "b", "2\r10", "B", "1", "e"];
        for (l, r) in [
            (numbers, numbers),
            (numbers, mixed),
            (texts, numbers),
            (mixed, texts),
            (texts, texts),
        ] {
            let mut db = sample();
            let (mut a, mut b) = (db.tables[0].clone(), db.tables[0].clone());
            (a.id, b.id) = (901, 902);
            let mut n = 0;
            for (t, vals) in [(&mut a, l), (&mut b, r)] {
                let number = vals == numbers;
                let f = t.fields.iter_mut().find(|f| f.id == CITY).unwrap();
                f.data_type = if number {
                    DataType::Number
                } else {
                    DataType::Text
                };
                t.records.clear();
                for v in vals {
                    n += 1;
                    let mut rec = Record {
                        id: n,
                        ..Default::default()
                    };
                    rec.values.insert(CITY, v.into());
                    t.records.push(rec);
                }
            }
            let mut rel = fmp12::graph::Relationship {
                left: 901,
                right: 902,
                ..Default::default()
            };
            rel.predicates = vec![fmp12::graph::Predicate {
                left_field: CITY,
                right_field: CITY,
                op: JoinOp::Equal,
            }];
            for t in [&a, &b] {
                let mut o = db.occurrences[0].clone();
                (o.id, o.base_table) = (t.id, t.id);
                db.occurrences.push(o);
            }
            db.tables.extend([a, b]);
            let all: Vec<usize> = (0..6).collect();
            let mut each: Vec<usize> = all
                .iter()
                .flat_map(|&i| db.hop(901, &[i], 902, &rel))
                .collect();
            each.sort_unstable();
            each.dedup();
            assert!(!each.is_empty());
            assert_eq!(db.hop(901, &all, 902, &rel), each, "{l:?} {r:?}");
        }
    }

    #[test]
    fn completions_offer_entered_values() {
        let db = sample();
        assert_eq!(db.completions(T, CITY, "r"), ["Rome"]);
        assert_eq!(db.completions(T, CITY, "O"), ["Oslo"]);
        assert!(db.completions(T, CITY, "rome").is_empty());
        assert!(db.completions(T, CITY, "").is_empty());
    }

    struct NoNames;
    impl fmp12::calc::Resolve for NoNames {
        fn occurrences(&self) -> Vec<(u32, String)> {
            Vec::new()
        }
        fn fields(&self, _: u32) -> Vec<(u32, String)> {
            Vec::new()
        }
    }

    /// A layout object's stored formula sees the object's value as `Self`
    /// (conditional formats, hide conditions, tooltips) and the window's
    /// found set.
    #[test]
    fn eval_with_self() {
        let db = sample();
        let compile = |s: &str| fmp12::calc::compile(s, 0, &NoNames).unwrap().tokens;
        let tokens = compile("Self > 40 and Self < 100");
        let ev = |v: i64| db.eval_with_self(&tokens, T, 0, Some(0), &Value::int(v), None);
        assert_eq!(ev(50).to_text(), "1");
        assert_eq!(ev(30).to_text(), "0");
        // Without a value, Self is not available.
        assert_eq!(db.eval_source("Self", T, 0, Some(0)).to_text(), "?");
        let found = [2, 0];
        let fs = FoundSet {
            table: T,
            records: &found,
            sort: &[NAME],
        };
        let tokens = compile("Get ( RecordNumber ) & \"/\" & Get ( FoundCount )");
        let v = db.eval_with_self(&tokens, T, 0, Some(0), &Value::empty(), Some(fs));
        assert_eq!(v.to_text(), "2/2");
    }

    /// LOC-02 §2.3: a new field's index language (option bytes 4–7) is
    /// the file locale's, `fmlocale::default_index_language`; a new file
    /// has no data-entry choice stored, so the system's settings apply.
    #[test]
    fn new_field_index_language() {
        let bytes = fmp12::schema_edit::new_file("T").unwrap();
        let mut file = fmp12::File::from_bytes(bytes).unwrap();
        let mut db = Database::load(&file).unwrap();
        let t = db.tables[0].id;
        let spec = FieldSpec::new("x", fmp12::schema::DataType::Text);
        let f = db.add_field(&mut file, t, &spec).unwrap();
        let o = &db.table(t).unwrap().field(f).unwrap().def.options;
        let lang = u32::from_be_bytes(o[4..8].try_into().unwrap());
        let want = fmlocale::default_index_language(db.file_locale());
        assert_eq!(lang, u32::from(want));
        assert_eq!(db.data_entry, fmlocale::DataEntryOption::AlwaysSystem);
    }

    /// LAY-03 v1.13 V70, byte 24 = 6 (`n116`): a date text stored earlier
    /// no longer reads as a date; a date made by a calculation is valid
    /// but its text is empty.
    #[test]
    fn get_as_date_with_no_date_order() {
        let mut db = sample();
        db.locale.no_dates = true;
        let compile = |s: &str| fmp12::calc::compile(s, 0, &NoNames).unwrap().tokens;
        let stored = typed_in("6/12/2026", DataType::Date, &db.locale);
        let probe = "\"[\" & GetAsDate ( Self ) & \"]\" & GetAsNumber ( GetAsDate ( Self ) ) & \
                     \"|\" & GetAsNumber ( Self ) & \"|\" & Day ( Self )";
        let got = db
            .eval_with_self(&compile(probe), T, 0, Some(0), &stored, None)
            .to_text();
        assert_eq!(got, "[?]?|0|?");
        let text = compile("GetAsDate ( \"6/12/2026\" )");
        let got = db.eval_with_self(&text, T, 0, Some(0), &Value::empty(), None);
        assert_eq!(got.to_text(), "?");
        for made in ["Date ( 6 ; 12 ; 2026 )", "GetAsDate ( 739779 )"] {
            let f = format!(
                "Let ( d = {made} ; \"[\" & d & \"]\" & IsEmpty ( d ) & \"|\" & \
                 GetAsNumber ( d ) & \"|\" & Day ( d ) )"
            );
            let got = db.eval_with_self(&compile(&f), T, 0, Some(0), &Value::empty(), None);
            assert_eq!(got.to_text(), "[]0|739779|12", "{made}");
        }
        // The other files read and write dates as before.
        db.locale.no_dates = false;
        let got = db.eval_with_self(&text, T, 0, Some(0), &Value::empty(), None);
        assert_eq!(got.to_text(), "6/12/2026");
    }

    /// LAY-03 v1.14 V74, V75, byte 24 = 6 (`n126`): a stored date or
    /// timestamp field gives its stored text as text, `?` only as a date;
    /// a timestamp's text is the empty date, a space and the time.
    #[test]
    fn stored_text_and_timestamps_with_no_date_order() {
        let mut db = sample();
        db.locale.no_dates = true;
        let compile = |s: &str| fmp12::calc::compile(s, 0, &NoNames).unwrap().tokens;
        let eval = |db: &Database, f: &str, v: &Value| {
            db.eval_with_self(&compile(f), T, 0, Some(0), v, None)
                .to_text()
        };
        // V74
        for raw in ["6/12/2026", "11/25/2020"] {
            let d = typed_in(raw, DataType::Date, &db.locale);
            let probe = "Self & \"|\" & GetAsText ( Self ) & \"|\" & Length ( Self ) & \"|\" & \
                         GetAsDate ( Self ) & \"|\" & GetAsNumber ( Self )";
            let want = format!("{raw}|{raw}|{}|?|0", raw.len());
            assert_eq!(eval(&db, probe, &d), want);
            assert_eq!(eval(&db, "Self", &d), raw);
        }
        let ts = typed_in("1/31/2024 1:45 PM", DataType::Timestamp, &db.locale);
        assert_eq!(
            eval(&db, "Self & \"|\" & GetAsText ( Self )", &ts),
            "1/31/2024 1:45 PM|1/31/2024 1:45 PM"
        );
        // V68: the timestamp stored with its date is `?` otherwise.
        let probe = "GetAsNumber ( Self ) & \"|\" & Day ( Self ) & \"|\" & GetAsDate ( Self )";
        assert_eq!(eval(&db, probe, &ts), "?|?|?");
        // V75
        let e = Value::empty();
        assert_eq!(
            eval(&db, "GetAsTimestamp ( \"1/31/2024 1:45 PM\" )", &e),
            "?"
        );
        for arg in ["\"1:45 PM\"", "\" 1:45 PM\"", "49500"] {
            let f = format!(
                "Let ( t = GetAsTimestamp ( {arg} ) ; \"[\" & t & \"]\" & GetAsNumber ( t ) & \
                 \"|\" & Year ( t ) )"
            );
            assert_eq!(eval(&db, &f, &e), "[ 1:45 PM]49500|1", "{arg}");
        }
        let f = "Let ( t = Timestamp ( Date ( 1 ; 31 ; 2024 ) ; Time ( 13 ; 45 ; 0 ) ) ; \
                 \"[\" & t & \"]\" & GetAsNumber ( t ) )";
        assert_eq!(eval(&db, f, &e), "[ 1:45 PM]63842305500");
    }
}
