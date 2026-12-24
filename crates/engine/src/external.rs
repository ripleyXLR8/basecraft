//! Table occurrences of another file's tables (SCH-04 §2.5, SCH-05),
//! read-only. The other file is a whole [`Database`] with its own login,
//! kept beside this one's tables, never among them: what writes looks the
//! table up in [`Database::tables`] and finds none, and a save sees this
//! file's tables alone. Its table ids are made by
//! [`fmp12::graph::external_id`], so they never meet this file's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fmp12::graph::{external_id, external_source};
use fmp12::schema::DataType;
use fmp12::security;

use crate::{Action, Database, split_rep_key, stored_text, typed_in};

/// The files of the FileMaker data sources in use, by source id, or the
/// error that keeps one closed: 100 file missing, 212 login refused…
pub type ExternalFiles = BTreeMap<u32, Result<Arc<Database>, u32>>;

impl Database {
    /// This database as the file of data source `source` of a file whose
    /// formats are `locale`: its tables take that file's ids for them, and
    /// what the account logged in may not view is dropped.
    // ponytail: its own data sources are not followed (their occurrences
    // have no table), so two files that refer to each other cannot loop.
    // ponytail: a snapshot: another window's later edits show when the
    // current file is opened again.
    pub fn into_external(mut self, source: u32, locale: &fmp12::schema::Locale) -> Database {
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
                    *v = stored_text(&typed_in(v, *ty, &own), locale);
                }
            };
            for (i, r) in t.records.iter_mut().enumerate() {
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
    /// file: the error that keeps that file closed, else 201 (read-only).
    pub fn external_error(&self, to: u32) -> Option<u32> {
        let o = self.occurrences.iter().find(|o| o.id == to)?;
        match self.external.get(&external_source(o.base_table)?) {
            Some(Err(code)) => Some(*code),
            Some(Ok(_)) => Some(crate::FIELD_DENIED),
            None => Some(100),
        }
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
