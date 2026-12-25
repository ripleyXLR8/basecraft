//! Table occurrences of another file's tables (SCH-04 §2.5, SCH-05). The
//! other file is a whole [`Database`] with its own login, kept beside this
//! one's tables, never among them: a save sees this file's tables alone.
//! Its table ids are made by [`fmp12::graph::external_id`], so they never
//! meet this file's.
//!
//! What this file reads is a view ([`Database::into_external`]). Changes
//! go to the [`Origin`] beside it, the other file's own database: it
//! applies its account's privileges, its auto-enter, lookups and
//! calculations, and the view is made again from it. They stay pending
//! until [`Database::save_foreign`] writes them to that file, or
//! [`Database::revert_foreign`] drops them. Without an origin
//! ([`Database::into_external`] alone) the tables are read-only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fmp12::graph::{external_id, external_source, native_id};
use fmp12::schema::{DataType, Locale};
use fmp12::security;

use fmstore::styled::Styled;

use crate::{Action, Database, FIELD_DENIED, Invalid, Table, split_rep_key, stored_text, typed_in};

/// The files of the FileMaker data sources in use, by source id, or the
/// error that keeps one closed: 100 file missing, 212 login refused…
pub type ExternalFiles = BTreeMap<u32, Result<Arc<Database>, u32>>;

/// The other file as it is written.
#[derive(Debug, Clone)]
pub struct Origin {
    source: u32,
    /// Its database (its own table ids and formats), pending changes in.
    now: Database,
    /// `now` before the pending changes; `None` when there are none.
    before: Option<Database>,
    /// The last commit inside a script's transaction, which waits for the
    /// transaction's to be written ([`Database::settle_foreign`]).
    settled: Option<(Database, Opened)>,
    /// The records those changes edited or made, by (table, record id).
    open: Opened,
    /// Records of the view (table, index) given out to be typed into.
    drafts: BTreeSet<(u32, usize)>,
}

type Opened = BTreeMap<(u32, u32), Open>;

#[derive(Debug, Clone, Copy)]
struct Open {
    created: bool,
    /// Auto-enter applies (a new record's serials on commit).
    auto: bool,
}

/// Values about to be set: table, record, values by key.
type Setting<'a> = (u32, usize, &'a [(u32, String)]);

/// What was typed into a record of the view.
struct Typed {
    table: u32,
    record: usize,
    /// The texts that differ, by value key.
    values: Vec<(u32, String)>,
    /// The style runs that differ, by value key.
    styles: Vec<(u32, Option<Styled>)>,
}

impl Origin {
    /// Whether records of `table` (its own id) can be changed. Not when its
    /// field options or record privileges may read a third file, which is
    /// not opened: a lookup would find nothing, a check pass or fail
    /// wrongly.
    fn writes(&self, table: u32) -> bool {
        use fmp12::valuelists::Source;
        let db = &self.now;
        let Some(t) = db.table(table) else {
            return false;
        };
        let other_list = |id: u32| {
            let l = db.value_lists.iter().find(|l| l.id == id);
            l.is_some_and(|l| matches!(l.source, Source::External { .. }))
        };
        let lists = |f: &crate::Field| f.def.validation_value_list();
        if t.fields.iter().any(|f| lists(f).is_some_and(other_list)) {
            return false;
        }
        if db.occurrences.iter().all(|o| o.source() == 0) {
            return true;
        }
        let limited = db
            .session()
            .is_some_and(|s| (0..4).any(|a| s.privileges().limit(table, a).is_some()));
        !limited
            && !t.fields.iter().any(|f| {
                f.def.lookup().is_some()
                    || f.auto_calc.is_some()
                    || f.validation_calc.is_some()
                    || lists(f).is_some()
            })
    }

    /// [`Database::validation_message`] of the view's `table`.
    pub(crate) fn message(&self, table: u32, record: usize, field: u32) -> Option<String> {
        self.now.validation_message(native_id(table), record, field)
    }

    /// The index of record `id` of `table`, `None` once deleted.
    fn position(db: &Database, table: u32, id: u32) -> Option<usize> {
        db.table(table)?.records.iter().position(|r| r.id == id)
    }

    fn id(&self, table: u32, record: usize) -> Option<u32> {
        Some(self.now.table(table)?.records.get(record)?.id)
    }

    /// Record `record` was changed or made, unless it was refused.
    fn opened(&mut self, table: u32, record: usize, open: Open) {
        if self.now.access.denied.is_none()
            && let Some(id) = self.id(table, record)
        {
            self.open.entry((table, id)).or_insert(open);
        }
    }

    fn type_of(&self, table: u32, key: u32) -> Option<DataType> {
        let f = self.now.table(table)?.field(split_rep_key(key).0)?;
        Some(f.data_type)
    }
}

/// A value of a file whose formats are `own`, in the formats `to`.
fn converted(v: &str, ty: DataType, own: &Locale, to: &Locale) -> String {
    match ty {
        DataType::Text | DataType::Container => v.to_string(),
        _ if own == to => v.to_string(),
        _ => stored_text(&typed_in(v, ty, own), to),
    }
}

/// [`converted`] for a value typed here: a number keeps its other
/// characters (`12 kg`).
fn typed_for(v: &str, ty: DataType, here: &Locale, own: &Locale) -> String {
    if ty != DataType::Number {
        return converted(v, ty, here, own);
    }
    if here.decimal == own.decimal {
        return v.to_string();
    }
    v.chars()
        .filter(|c| *c != own.decimal)
        .map(|c| if c == here.decimal { own.decimal } else { c })
        .collect()
}

impl Database {
    /// [`Database::into_external`], its records open to changes.
    // ponytail: the other file is held twice (its database and the view);
    // keep only the records apart if large files make memory short.
    pub fn into_writable_external(self, source: u32, locale: &Locale) -> Database {
        let origin = Origin {
            source,
            now: self.clone(),
            before: None,
            settled: None,
            open: BTreeMap::new(),
            drafts: BTreeSet::new(),
        };
        let mut view = self.into_external(source, locale);
        view.origin = Some(Box::new(origin));
        view
    }

    /// The view made again from its origin.
    // ponytail: the whole file each time, as each commit saves it whole;
    // only the changed records if large files make edits slow.
    fn show(&mut self, o: Box<Origin>) {
        let locale = self.locale.clone();
        *self = o.now.clone().into_external(o.source, &locale);
        self.origin = Some(o);
    }

    fn foreign_mut(&mut self, source: u32) -> Option<&mut Database> {
        let view = self.external.get_mut(&source)?.as_mut().ok()?;
        Some(Arc::make_mut(view))
    }

    /// The origin of `table`, another file's, when its records can be
    /// changed.
    pub(crate) fn origin_of(&self, table: u32) -> Option<&Origin> {
        external_source(table)?;
        let o = self.foreign(table).unwrap_or(self).origin.as_deref()?;
        o.writes(native_id(table)).then_some(o)
    }

    pub(crate) fn origin_can(&self, action: Action, table: u32, record: Option<usize>) -> bool {
        self.origin_of(table)
            .is_some_and(|o| o.now.can(action, native_id(table), record))
    }

    /// The access of a field that can be changed; `None` where it is only
    /// read: containers (they have files of their own) and globals too.
    pub(crate) fn origin_access(&self, table: u32, field: u32) -> Option<u8> {
        let (o, t) = (self.origin_of(table)?, native_id(table));
        let f = o.now.table(t)?.field(field)?;
        (f.data_type != DataType::Container && !f.def.global())
            .then(|| o.now.field_access(t, field))
    }

    /// Runs `f` on the origin of `table` (given its own id), after what was
    /// typed into the view, then shows the result.
    fn change<T>(&mut self, table: u32, f: impl FnOnce(&mut Origin, u32) -> T) -> Option<T> {
        let source = external_source(table)?;
        self.absorb(source, None);
        let view = self.foreign_mut(source)?;
        let mut o = view.origin.take()?;
        let first = o.before.is_none();
        if first {
            o.before = Some(o.now.clone());
        }
        o.now.access.denied = None;
        let out = f(&mut o, native_id(table));
        let denied = o.now.access.denied.take();
        // A refusal changed nothing.
        if first && denied.is_some() {
            o.before = None;
        }
        view.show(o);
        if denied.is_some() {
            self.access.denied = denied;
        }
        Some(out)
    }

    /// [`Database::set_values_with`] on another file's table.
    pub(crate) fn set_foreign(
        &mut self,
        table: u32,
        record: usize,
        values: &[(u32, String)],
        auto: bool,
    ) {
        if let Some(source) = external_source(table) {
            self.absorb(source, Some((table, record, values)));
        }
        let here = self.locale.clone();
        self.change(table, |o, t| {
            let own: Vec<(u32, String)> = values
                .iter()
                .filter_map(|(k, v)| {
                    let ty = o.type_of(t, *k)?;
                    Some((*k, typed_for(v, ty, &here, &o.now.locale)))
                })
                .collect();
            o.now.set_values_with(t, record, &own, auto);
            let created = false;
            o.opened(t, record, Open { created, auto });
        });
    }

    /// [`Database::store_styles`] on another file's table, after the value
    /// was set: nothing when that was refused, or the field is not to be
    /// changed. (Not the record's own privilege: the value just set may
    /// have closed it.)
    pub(crate) fn foreign_styles(&mut self, table: u32, record: usize, key: u32, v: &calc::Value) {
        let field = split_rep_key(key).0;
        if self.access.denied.is_some() || self.field_access(table, field) != security::MODIFIABLE {
            return;
        }
        self.change(table, |o, t| o.now.store_styles(t, record, key, v));
    }

    /// [`Database::new_record_with`], or the duplicate of record `of`, in
    /// another file's table.
    pub(crate) fn new_foreign(
        &mut self,
        table: u32,
        of: Option<usize>,
        auto: bool,
    ) -> Option<usize> {
        self.change(table, |o, t| {
            let r = match of {
                Some(r) => o.now.duplicate_record(t, r),
                None => o.now.new_record_with(t, auto),
            }?;
            let created = true;
            o.opened(t, r, Open { created, auto });
            Some(r)
        })?
    }

    /// Whether record `record` of another file's table was made since that
    /// file was last saved.
    pub fn is_new_foreign(&self, table: u32, record: usize) -> bool {
        let t = native_id(table);
        self.origin_of(table).is_some_and(|o| {
            o.id(t, record)
                .and_then(|id| o.open.get(&(t, id)))
                .is_some_and(|x| x.created)
        })
    }

    /// Drops record `record` of another file's table, just made.
    pub(crate) fn drop_new_foreign(&mut self, table: u32, record: usize) {
        if !self.is_new_foreign(table, record) {
            return;
        }
        self.change(table, |o, t| {
            let Some(id) = o.id(t, record) else { return };
            o.open.remove(&(t, id));
            if let Some(x) = o.now.tables.iter_mut().find(|x| x.id == t) {
                x.records.remove(record);
            }
        });
    }

    /// [`Database::delete_record`] in another file's table, with the
    /// cascades of that file's own relationships.
    pub(crate) fn delete_foreign(&mut self, table: u32, record: usize) -> Vec<(u32, u32)> {
        let source = external_source(table).unwrap_or(0);
        self.change(table, |o, t| o.now.delete_record(t, record))
            .unwrap_or_default()
            .into_iter()
            .map(|(t, id)| (external_id(source, t), id))
            .collect()
    }

    /// The table whose texts are typed into in place, for record `record`:
    /// this file's, or the view of another file's when its records can be
    /// changed (what is typed goes there at the next change or commit).
    pub fn table_mut(&mut self, table: u32, record: usize) -> Option<&mut Table> {
        let Some(source) = external_source(table) else {
            return self.tables.iter_mut().find(|t| t.id == table);
        };
        self.origin_of(table)?;
        let view = self.foreign_mut(source)?;
        view.origin.as_mut()?.drafts.insert((table, record));
        view.tables.iter_mut().find(|t| t.id == table)
    }

    /// The view of data source `source`'s file with its origin.
    fn view(&self, source: u32) -> Option<(&Database, &Origin)> {
        let view = self.external.get(&source)?.as_deref().ok()?;
        Some((view, view.origin.as_deref()?))
    }

    /// What was typed into the view of `source` and is not in its origin.
    fn typed_foreign(&self, source: u32) -> Vec<Typed> {
        let Some((view, o)) = self.view(source) else {
            return Vec::new();
        };
        let typed = |&(table, record): &(u32, usize)| {
            if view.access.hidden.contains(&(table, record)) {
                return None;
            }
            let t = native_id(table);
            let own = o.now.table(t)?.records.get(record)?;
            let rec = view.table(table)?.records.get(record)?;
            let seen = |k: &u32| o.now.field_access(t, split_rep_key(*k).0) != security::NO_ACCESS;
            let was: BTreeMap<u32, String> = own
                .values
                .iter()
                .filter(|(k, _)| seen(k))
                .filter_map(|(k, v)| {
                    let ty = o.type_of(t, *k)?;
                    Some((*k, converted(v, ty, &o.now.locale, &view.locale)))
                })
                .collect();
            let styles: BTreeMap<u32, Option<Styled>> = rec
                .styles
                .keys()
                .chain(own.styles.keys())
                .filter(|k| seen(k) && rec.styles.get(k) != own.styles.get(k))
                .map(|k| (*k, rec.styles.get(k).cloned()))
                .collect();
            let mut keys = crate::stored::changed_keys(&was, &rec.values);
            keys.extend(styles.keys());
            keys.sort_unstable();
            keys.dedup();
            let text = |k: u32| (k, rec.values.get(&k).cloned().unwrap_or_default());
            (!keys.is_empty()).then(|| Typed {
                table,
                record,
                values: keys.into_iter().map(text).collect(),
                styles: styles.into_iter().collect(),
            })
        };
        o.drafts.iter().filter_map(typed).collect()
    }

    /// What was typed into the view goes to the origin, as data entry
    /// does, except the `values` about to be set in record `(table, record)`.
    fn absorb(&mut self, source: u32, but: Option<Setting>) {
        if self.view(source).is_none_or(|(_, o)| o.drafts.is_empty()) {
            return;
        }
        let typed = self.typed_foreign(source);
        if let Some(o) = self.foreign_mut(source).and_then(|v| v.origin.as_mut()) {
            o.drafts.clear();
        }
        for mut x in typed {
            let (t, r) = (x.table, x.record);
            if let Some((_, _, set)) = but.filter(|b| (b.0, b.1) == (t, r)) {
                x.values.retain(|(k, _)| !set.iter().any(|(s, _)| s == k));
            }
            if x.values.is_empty() {
                continue;
            }
            let keys: Vec<u32> = x.values.iter().map(|(k, _)| *k).collect();
            if self.refuse_edit(t, r, &keys) {
                continue;
            }
            self.set_foreign(t, r, &x.values, true);
            if x.styles.is_empty() {
                continue;
            }
            self.change(t, |o, t| {
                if let Some(tb) = o.now.tables.iter_mut().find(|x| x.id == t) {
                    for (k, s) in x.styles {
                        tb.set_styled(r, k, s);
                    }
                }
            });
        }
    }

    /// The data sources whose file has changes not saved.
    pub fn pending_sources(&self) -> Vec<u32> {
        let changed = |s: &u32| {
            self.view(*s)
                .is_some_and(|(_, o)| o.before.is_some() || !self.typed_foreign(*s).is_empty())
        };
        self.external.keys().copied().filter(changed).collect()
    }

    /// Whether records of other files have changes not saved.
    pub fn foreign_pending(&self) -> bool {
        !self.pending_sources().is_empty()
    }

    /// The fields of the pending records of other files that fail their
    /// file's validation: [`Database::validate`] after data entry
    /// (`entry`), else [`Database::validate_script`].
    pub fn validate_foreign(&mut self, entry: bool) -> Vec<(u32, usize, Invalid)> {
        let mut out = Vec::new();
        for s in self.pending_sources() {
            self.absorb(s, None);
            let Some((_, o)) = self.view(s) else {
                continue;
            };
            for (t, id) in o.open.keys() {
                let Some(r) = Origin::position(&o.now, *t, *id) else {
                    continue;
                };
                let errs = match entry {
                    true => o.now.validate(*t, r),
                    false => o.now.validate_script(*t, r),
                };
                out.extend(errs.into_iter().map(|e| (external_id(s, *t), r, e)));
            }
        }
        out
    }

    /// Commits the pending changes of the other files: their records'
    /// serials on commit and modification counts, then `save` writes each
    /// file (its data source, its database). A file `save` refuses keeps
    /// its changes pending, as do the files after it.
    pub fn save_foreign<E>(
        &mut self,
        mut save: impl FnMut(u32, &Database) -> Result<(), E>,
    ) -> Result<(), E> {
        for s in self.pending_sources() {
            self.absorb(s, None);
            let Some(view) = self.foreign_mut(s) else {
                continue;
            };
            // Privileges may have refused all that was typed.
            let Some(mut o) = view.origin.take_if(|o| o.before.is_some()) else {
                continue;
            };
            let mut next = o.now.clone();
            for ((t, id), open) in &o.open {
                match Origin::position(&next, *t, *id) {
                    Some(r) if !open.created => next.commit_record(*t, r),
                    Some(r) if open.auto => next.assign_serials(*t, r, crate::When::Commit),
                    _ => {}
                }
            }
            if let Err(e) = save(s, &next) {
                view.origin = Some(o);
                return Err(e);
            }
            o.now = next;
            o.before = None;
            o.settled = None;
            o.open.clear();
            view.show(o);
        }
        Ok(())
    }

    /// The pending changes are committed inside a script's transaction:
    /// [`Database::undo_foreign`] goes back to here, while
    /// [`Database::revert_foreign`] drops them all.
    pub fn settle_foreign(&mut self) {
        for s in self.pending_sources() {
            self.absorb(s, None);
            if let Some(o) = self.foreign_mut(s).and_then(|v| v.origin.as_mut()) {
                o.settled = o.before.is_some().then(|| (o.now.clone(), o.open.clone()));
            }
        }
    }

    /// Drops the pending changes of the other files, what was typed
    /// included. Serial numbers and record ids taken stay taken (REC-06
    /// §2.1), as in this file.
    pub fn revert_foreign(&mut self) {
        self.rewind(true);
    }

    /// [`Database::revert_foreign`], up to the last
    /// [`Database::settle_foreign`].
    pub fn undo_foreign(&mut self) {
        self.rewind(false);
    }

    fn rewind(&mut self, all: bool) {
        for s in self.pending_sources() {
            let Some(view) = self.foreign_mut(s) else {
                continue;
            };
            let Some(mut o) = view.origin.take() else {
                continue;
            };
            if all {
                o.settled = None;
            }
            let was = match &o.settled {
                Some(settled) => Some(settled.clone()),
                None => o.before.take().map(|b| (b, Opened::new())),
            };
            if let Some((mut was, open)) = was {
                for (t, n) in was.tables.iter_mut().zip(&o.now.tables) {
                    t.next_record_id = n.next_record_id;
                    for (f, g) in t.fields.iter_mut().zip(&n.fields) {
                        f.def.serial_next.clone_from(&g.def.serial_next);
                    }
                }
                (o.now, o.open) = (was, open);
            }
            o.drafts.clear();
            view.show(o);
        }
    }

    /// The database of data source `source` as `file`, its new state on
    /// disk, has it: for the same account, with its privileges as they are
    /// now. [`fmp12::Error::LoginRequired`] when the account is gone.
    pub fn reload_foreign(
        &self,
        source: u32,
        file: &fmp12::File,
    ) -> Result<Database, fmp12::Error> {
        let view = self.external.get(&source).and_then(|v| v.as_ref().ok());
        let Some(s) = view.and_then(|v| v.access.session.clone()) else {
            return Database::load(file);
        };
        let sec = crate::access::load_security(file)?;
        let s = sec.resume(&s).ok_or(fmp12::Error::LoginRequired)?;
        Database::load_except(file, Some(s), &BTreeSet::new())
    }

    /// This database as the file of data source `source` of a file whose
    /// formats are `locale`: its tables take that file's ids for them, and
    /// what the account logged in may not view is dropped.
    // ponytail: its own data sources are not followed (their occurrences
    // have no table), so two files that refer to each other cannot loop.
    pub fn into_external(mut self, source: u32, locale: &Locale) -> Database {
        let own = self.locale.clone();
        let hidden: BTreeSet<(u32, usize)> = self
            .tables
            .iter()
            .flat_map(|t| (0..t.records.len()).map(|r| (t.id, r)))
            .filter(|(t, r)| !self.can(Action::View, *t, Some(*r)))
            .collect();
        let denied: BTreeSet<(u32, u32)> = self
            .tables
            .iter()
            .flat_map(|t| t.fields.iter().map(|f| (t.id, f.id)))
            .filter(|(t, f)| self.field_access(*t, *f) == security::NO_ACCESS)
            .collect();
        for t in self.tables.iter_mut() {
            let id = t.id;
            let shown = |k: &u32| !denied.contains(&(id, split_rep_key(*k).0));
            // Records keep dates, times and numbers in their file's formats.
            let types: BTreeMap<u32, DataType> = t
                .fields
                .iter()
                .filter(|f| !matches!(f.data_type, DataType::Text | DataType::Container))
                .map(|f| (f.id, f.data_type))
                .collect();
            let convert = |k: &u32, v: &mut String| {
                if own != *locale
                    && let Some(ty) = types.get(&split_rep_key(*k).0)
                {
                    *v = converted(v, *ty, &own, locale);
                }
            };
            for (i, r) in t.records.iter_mut().enumerate() {
                // Results stay those the file keeps, not made again from
                // what is left of the record.
                if r.calc_basis
                    .is_some_and(|b| b == crate::values_print(&r.values))
                {
                    r.calc_basis = Some(crate::stored::FROM_FILE);
                }
                if hidden.contains(&(id, i)) {
                    r.values.clear();
                }
                r.values.retain(|k, _| shown(k));
                r.styles.retain(|k, _| r.values.contains_key(k));
                r.calc_styles.retain(|k, _| r.values.contains_key(k));
                r.values.iter_mut().for_each(|(k, v)| convert(k, v));
            }
            t.globals.retain(|k, _| shown(k));
            t.global_styles.retain(|k, _| t.globals.contains_key(k));
            t.globals.iter_mut().for_each(|(k, v)| convert(k, v));
            t.id = external_id(source, id);
        }
        for o in self.occurrences.iter_mut() {
            o.base_table = match o.source() {
                0 => external_id(source, o.base_table),
                _ => 0,
            };
        }
        self.access.hidden = hidden
            .into_iter()
            .map(|(t, r)| (external_id(source, t), r))
            .collect();
        self.locale = locale.clone();
        self
    }

    /// The other file holding `table`, when it is not this file's.
    pub fn foreign(&self, table: u32) -> Option<&Database> {
        self.external.get(&external_source(table)?)?.as_deref().ok()
    }

    /// Why occurrence `to` cannot be changed, when its table is in another
    /// file: the error that keeps that file closed, else 201, for what is
    /// not done on another file's tables (Replace Field Contents,
    /// Relookup…). [`Database::write_error`] is for record edits.
    pub fn external_error(&self, to: u32) -> Option<u32> {
        let o = self.occurrences.iter().find(|o| o.id == to)?;
        match self.external.get(&external_source(o.base_table)?) {
            Some(Err(code)) => Some(*code),
            Some(Ok(_)) => Some(FIELD_DENIED),
            None => Some(100),
        }
    }

    /// Why no record of occurrence `to` can be edited, whatever the
    /// account: the other file is closed, or its table is only read (201).
    pub fn write_error(&self, to: u32) -> Option<u32> {
        let code = self.external_error(to)?;
        let o = self.occurrences.iter().find(|o| o.id == to)?;
        (code != FIELD_DENIED || self.origin_of(o.base_table).is_none()).then_some(code)
    }

    /// Gives this file the other files its occurrences show; `file` is the
    /// one it was loaded from. Formulas naming their fields read again;
    /// all else stays as it is in memory (records, layouts not saved yet),
    /// and no byte of either file changes.
    pub fn attach_external(
        &mut self,
        file: &mut fmp12::File,
        external: ExternalFiles,
    ) -> Result<(), fmp12::schema_edit::EditError> {
        self.external = external;
        file.set_external_tables(self.external_schema());
        let kept = self.tables.iter().map(|t| t.id).collect();
        let fresh = Database::load_except(file, self.access.session.clone(), &kept)?;
        for t in fresh.tables {
            let Some(own) = self.tables.iter_mut().find(|o| o.id == t.id) else {
                continue;
            };
            for f in t.fields {
                if let Some(o) = own.fields.iter_mut().find(|o| o.id == f.id) {
                    o.calc = f.calc;
                    o.auto_calc = f.auto_calc;
                    o.validation_calc = f.validation_calc;
                }
            }
        }
        self.custom_functions = fresh.custom_functions;
        self.recalc = Default::default();
        // A calculation may no longer be stored.
        self.joins = Default::default();
        Ok(())
    }

    /// The other files' tables, for names.
    pub fn external_schema(&self) -> Vec<fmp12::schema::Table> {
        self.external
            .values()
            .flatten()
            .flat_map(|d| &d.tables)
            .map(crate::Table::schema)
            .collect()
    }
}
