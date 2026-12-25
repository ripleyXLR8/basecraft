//! Logging in and the privileges of the logged-in account: which records,
//! fields, layouts and scripts it may use, as FileMaker enforces them.

use fmp12::security::{self, Level, PrivilegeSet, Security, Session};

use crate::{Database, Value};

/// The file is read-only (SEC-01 v1.2 L20: every account step).
pub const READ_ONLY: u32 = 6;
/// "Command is invalid" (an empty account name).
pub const INVALID: u32 = 5;
/// FileMaker's "insufficient privileges".
pub const PRIVILEGES: u32 = 9;
/// FileMaker's "record access is denied".
pub const RECORD_DENIED: u32 = 200;
/// No such account (FileMaker 26 gives 212 to Delete Account, Reset
/// Account Password and Enable Account).
pub const NO_ACCOUNT: u32 = 212;
/// An account of that name exists (Add Account).
pub const NAME_EXISTS: u32 = 12;
/// "User does not have sufficient privileges to modify administrator account".
pub const ADMIN_ACCOUNT: u32 = 217;
/// "Field access is denied".
pub const FIELD_DENIED: u32 = 201;
/// FileMaker's alert when a privilege does not allow an action.
pub const DENIED_MESSAGE: &str = "Your access privileges do not allow you to perform this action.";

/// The file's accounts and privileges, with the accounts' clock set to
/// local time first (SEC-01 v1.3: key `0A` and the expiry check are
/// local, calc's clock).
pub(crate) fn load_security(file: &fmp12::File) -> Result<Security, fmp12::Error> {
    security::set_utc_offset(calc::functions::utc_offset_secs);
    Security::load(file)
}

/// What FileMaker draws for a value the account may not see.
pub const NO_ACCESS_TEXT: &str = "<No Access>";

/// The actions of a record privilege.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Create = 0,
    View = 1,
    Edit = 2,
    Delete = 3,
}

thread_local! {
    /// How many [`ForFile`] are held.
    static FOR_FILE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// How many [`ForCalc`] are held.
    static FOR_CALC: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// A record privilege's calculation is being evaluated.
    static DECIDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While held, values are read for the file, not for the account: what is
/// kept in records or decides about them (stored calculations, auto-enter
/// calculations, validation, record privileges, cascading deletes, match
/// field indexes) is the same whoever is logged in. Every other read gives
/// an empty value where the account has no access ([`Database::value_in`]).
pub(crate) struct ForFile(());

impl ForFile {
    pub(crate) fn enter() -> Self {
        FOR_FILE.with(|n| n.set(n.get() + 1));
        ForFile(())
    }
}

impl Drop for ForFile {
    fn drop(&mut self) {
        FOR_FILE.with(|n| n.set(n.get() - 1));
    }
}

pub(crate) fn for_file() -> bool {
    FOR_FILE.with(|n| n.get() > 0)
}

/// While held, a calculation field is being evaluated: it reads fields the
/// account may not, as in FileMaker 26, where the calculation's own access
/// decides. Records the account may not view stay hidden.
pub(crate) struct ForCalc(());

impl ForCalc {
    pub(crate) fn enter() -> Self {
        FOR_CALC.with(|n| n.set(n.get() + 1));
        ForCalc(())
    }
}

impl Drop for ForCalc {
    fn drop(&mut self) {
        FOR_CALC.with(|n| n.set(n.get() - 1));
    }
}

impl Database {
    /// Opens a protected file with an account name and password (the login
    /// dialog's). The file's own "Log in using" is not tried.
    pub fn load_as(
        file: &fmp12::File,
        account: &str,
        password: &str,
    ) -> Result<Self, fmp12::Error> {
        let sec = load_security(file)?;
        let session = sec.login(account, password).map_err(fmp12::Error::Login)?;
        Self::load_with(file, Some(session))
    }

    /// Opens a file as `[Guest]` (the login dialog's guest button, SEC-01
    /// §2.3): no password; the guest account must be active.
    pub fn load_as_guest(file: &fmp12::File) -> Result<Self, fmp12::Error> {
        let sec = load_security(file)?;
        let session = sec.login_guest().map_err(fmp12::Error::Login)?;
        Self::load_with(file, Some(session))
    }

    /// Opens a file with an account that must change its password (or
    /// whose password expired): logs in with the old password and sets the
    /// new one, saved with the file.
    pub fn load_changing_password(
        file: &fmp12::File,
        account: &str,
        old: &str,
        new: &str,
    ) -> Result<Self, fmp12::Error> {
        let mut sec = load_security(file)?;
        let session = sec
            .change_password(account, old, new)
            .map_err(|e| match e {
                security::ChangeError::Login(e) => fmp12::Error::Login(e),
                e => fmp12::Error::Security(e.to_string()),
            })?;
        let mut db = Self::load_with(file, Some(session))?;
        db.record(sec);
        Ok(db)
    }

    /// The account logged in, `None` for a database built in memory.
    pub fn session(&self) -> Option<&Session> {
        self.access.session.as_ref()
    }

    /// Reloads accounts and privilege sets after File › Manage › Security
    /// changed `file`; the logged-in account keeps its session with its
    /// privileges as they are now.
    pub fn refresh_security(&mut self, file: &fmp12::File) -> Result<(), fmp12::Error> {
        let sec = load_security(file)?;
        self.set_security(sec);
        self.access.pending.clear();
        Ok(())
    }

    fn set_security(&mut self, sec: Security) {
        if let Some(s) = self.access.session.as_ref().and_then(|s| sec.resume(s)) {
            self.access.session = Some(s);
        }
        self.accounts = sec.accounts.clone();
        self.privilege_sets = sec.sets.clone();
        self.access.security = Some(sec);
    }

    /// The file's accounts and privileges, with the changes not saved yet.
    pub fn security(&self) -> Option<&Security> {
        self.access.security.as_ref()
    }

    /// Re-Login: another account of the file, one attempt. On failure
    /// the account logged in stays, with no alert (SEC-01 v1.2 L15). An
    /// inactive account gives 210 whatever the password (its state is
    /// checked first, v1.4 L25); a wrong password or an unknown name 212;
    /// an expired password 211 (v1.3 L24).
    pub fn relogin(&mut self, account: &str, password: &str) -> Result<(), u32> {
        let sec = self.access.security.as_ref().ok_or(PRIVILEGES)?;
        let s = sec.login(account, password).map_err(|e| e.code())?;
        self.access.session = Some(s);
        Ok(())
    }

    /// Re-Login's guest button (SEC-01 §2.3): `[Guest]` when it is active.
    pub fn relogin_guest(&mut self) -> Result<(), u32> {
        let sec = self.access.security.as_ref().ok_or(PRIVILEGES)?;
        let s = sec.login_guest().map_err(|e| e.code())?;
        self.access.session = Some(s);
        Ok(())
    }

    /// Change Password of the logged-in account (206, 208, 209, 212); on
    /// a read-only file a change that is otherwise valid gives 6 and
    /// changes nothing (SEC-01 v1.4 L27: 6 last).
    pub fn change_password(&mut self, old: &str, new: &str) -> Result<(), u32> {
        let name = self.session().ok_or(PRIVILEGES)?.account_name().to_string();
        let mut sec = self.access.security.clone().ok_or(PRIVILEGES)?;
        let s = sec.change_password(&name, old, new).map_err(|e| e.code())?;
        self.writable()?;
        self.record(sec);
        self.access.session = Some(s);
        Ok(())
    }

    /// 6 on a read-only file: the last check of the account steps (SEC-01
    /// v1.4 L26), after the privilege (9), name (5, 212) and other checks.
    fn writable(&self) -> Result<(), u32> {
        if self.access.read_only {
            return Err(READ_ONLY);
        }
        Ok(())
    }

    /// Whether the account may manage accounts at all: full access or
    /// "manage accounts" (9). Checked first (SEC-01 v1.4 L26).
    fn may_manage_accounts(&self) -> Result<(), u32> {
        if self
            .own_set()
            .is_none_or(|s| s.allows(security::flag::MANAGE_ACCOUNTS))
        {
            return Ok(());
        }
        Err(PRIVILEGES)
    }

    /// Whether the account may add, delete, reset or enable accounts of
    /// privilege set `set`: full access, or "manage accounts" for sets
    /// other than [Full Access] (FileMaker's 9 and 217).
    fn may_manage(&self, set: u32) -> Result<(), u32> {
        self.may_manage_accounts()?;
        if set == 1 && self.own_set().is_some_and(|s| !s.full_access()) {
            return Err(ADMIN_ACCOUNT);
        }
        Ok(())
    }

    /// Changes the account named `name` with `f`, after the privilege check.
    fn edit_account(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut security::Account),
    ) -> Result<(), u32> {
        self.may_manage_accounts()?;
        let mut sec = self.access.security.clone().ok_or(PRIVILEGES)?;
        let a = sec.account_named(name).ok_or(NO_ACCOUNT)?;
        self.may_manage(a.privilege_set)?;
        let id = a.id;
        if let Some(a) = sec.accounts.iter_mut().find(|a| a.id == id) {
            f(a);
        }
        self.store(sec)
    }

    /// Keeps `sec` if FileMaker's rules allow it (one active full access
    /// account stays…), then 6 on a read-only file (last); written by
    /// [`Database::save`].
    fn store(&mut self, sec: Security) -> Result<(), u32> {
        let ok = sec.accounts.iter().any(|a| {
            a.privilege_set == 1
                && a.active
                && !a.is_guest()
                && a.auth_type() == security::AuthType::FileMaker
        });
        if !ok {
            return Err(ADMIN_ACCOUNT);
        }
        self.writable()?;
        self.record(sec);
        Ok(())
    }

    /// Keeps a change made by the logged-in account, for [`Database::save`].
    fn record(&mut self, sec: Security) {
        if let Some(s) = self.access.session.clone() {
            match self.access.pending.last_mut() {
                Some((by, last)) if *by == s => *last = sec.clone(),
                _ => self.access.pending.push((s, sec.clone())),
            }
        }
        self.set_security(sec);
    }

    /// Add Account: a FileMaker account with privilege set `set` (by name).
    pub fn add_account(
        &mut self,
        name: &str,
        password: &str,
        set: &str,
        must_change: bool,
    ) -> Result<(), u32> {
        let mut sec = self.access.security.clone().ok_or(PRIVILEGES)?;
        let set = sec.set_named(set).ok_or(PRIVILEGES)?.id;
        self.may_manage(set)?;
        if sec.account_named(name).is_some() {
            return Err(NAME_EXISTS);
        }
        if name.trim().is_empty() {
            return Err(crate::access::INVALID);
        }
        let mut a = security::Account::new(name, password, set);
        a.must_change = must_change;
        sec.add_account(a);
        self.store(sec)
    }

    /// Delete Account (not the account logged in).
    pub fn delete_account(&mut self, name: &str) -> Result<(), u32> {
        self.may_manage_accounts()?;
        let mut sec = self.access.security.clone().ok_or(PRIVILEGES)?;
        let a = sec.account_named(name).ok_or(NO_ACCOUNT)?;
        self.may_manage(a.privilege_set)?;
        let id = a.id;
        if self.session().is_some_and(|s| s.account_id() == id) {
            return Err(PRIVILEGES);
        }
        sec.accounts.retain(|a| a.id != id);
        self.store(sec)
    }

    /// Reset Account Password.
    pub fn reset_account_password(
        &mut self,
        name: &str,
        password: &str,
        must_change: bool,
    ) -> Result<(), u32> {
        self.edit_account(name, |a| {
            a.set_password(password);
            a.must_change = must_change;
        })
    }

    /// Enable Account: activate or deactivate.
    pub fn enable_account(&mut self, name: &str, active: bool) -> Result<(), u32> {
        self.edit_account(name, |a| a.active = active)
    }

    /// Writes the accounts changed by script steps into `bytes` (the rest
    /// of [`Database::save`]), as the logged-in account.
    pub(crate) fn save_security(&self, mut bytes: Vec<u8>) -> Result<Vec<u8>, fmp12::Error> {
        for (s, sec) in &self.access.pending {
            let file = fmp12::File::from_bytes(bytes)?;
            bytes =
                security::save(&file, s, sec).map_err(|e| fmp12::Error::Security(e.to_string()))?;
        }
        Ok(bytes)
    }

    /// The privilege set in effect: `None` (no restriction) also while a
    /// full-access script's step runs (CAL-30 §2.3).
    fn set(&self) -> Option<&PrivilegeSet> {
        if self.access.elevated {
            return None;
        }
        self.own_set()
    }

    /// The logged-in account's own set, in a full-access script too: the
    /// account steps are written as that account ([`Database::save`]).
    fn own_set(&self) -> Option<&PrivilegeSet> {
        self.access.session.as_ref().map(|s| s.privileges())
    }

    pub fn full_access(&self) -> bool {
        self.set().is_none_or(|s| s.full_access())
    }

    /// [`Database::full_access`] of the account itself, in a full-access
    /// script too: what a dialog left open for the user goes by.
    pub fn own_full_access(&self) -> bool {
        self.own_set().is_none_or(|s| s.full_access())
    }

    /// One of the set's other privileges ([`security::flag`]).
    pub fn allows(&self, flag: u16) -> bool {
        self.set().is_none_or(|s| s.allows(flag))
    }

    pub fn can_print(&self) -> bool {
        self.allows(security::flag::PRINT)
    }

    pub fn can_export(&self) -> bool {
        self.allows(security::flag::EXPORT)
    }

    /// Whether the account may do `action` on `record` of `table` (`None`
    /// for a record not created yet). An action limited by a calculation
    /// is allowed where the calculation is true for the record.
    /// Another file's table: as its own account may, and only viewed when
    /// that file is not written ([`crate::Origin`]).
    pub fn can(&self, action: Action, table: u32, record: Option<usize>) -> bool {
        (action == Action::View || self.through() == security::MODIFIABLE)
            && self.may(action, table, record)
    }

    /// « Records via this layout » of [`crate::Access::layout`].
    fn through(&self) -> u8 {
        self.access
            .layout
            .map_or(security::MODIFIABLE, |l| self.layout_records(l))
    }

    /// Whether the layout in use shows no record at all.
    pub(crate) fn blind(&self) -> bool {
        self.through() == security::NO_ACCESS
    }

    /// [`Database::can`] whatever the layout. A record that cannot be
    /// viewed cannot be edited either (FileMaker 26: 200).
    pub(crate) fn may(&self, action: Action, table: u32, record: Option<usize>) -> bool {
        (action != Action::Edit || self.right(Action::View, table, record))
            && self.right(action, table, record)
    }

    /// The privilege set's right alone.
    fn right(&self, action: Action, table: u32, record: Option<usize>) -> bool {
        if fmp12::graph::external_source(table).is_some() {
            let db = self.foreign(table).unwrap_or(self);
            return db.table(table).is_some()
                && record.is_none_or(|r| !db.access.hidden.contains(&(table, r)))
                && (action == Action::View || self.origin_can(action, table, record));
        }
        let Some(set) = self.set() else {
            return true;
        };
        let a = set.table(table);
        let level = [a.create, a.view, a.edit, a.delete][action as usize];
        match level {
            Level::Yes => true,
            Level::No => false,
            Level::Limited => {
                let Some(l) = set.limit(table, action as usize) else {
                    return false;
                };
                if matches!(action, Action::View | Action::Edit)
                    && !self.access.open.is_empty()
                    && (record.and_then(|r| self.id_of(table, r)))
                        .is_some_and(|id| self.access.open.contains(&(table, id)))
                {
                    return true;
                }
                // It reads the real values, denied ones too. One that asks
                // for the access it decides (Get ( RecordAccess )) has none.
                if DECIDING.with(|d| d.replace(true)) {
                    return false;
                }
                let _file = ForFile::enter();
                let to = fmp12::calc::context(&l.context).unwrap_or(0);
                let v = self.eval_tokens_in(&l.tokens, table, to, record, None);
                DECIDING.with(|d| d.set(false));
                v.is_ok_and(|v: Value| v.truth())
            }
        }
    }

    /// Field access: [`security::MODIFIABLE`], [`security::VIEW_ONLY`] or
    /// [`security::NO_ACCESS`]. `field` may be the key of a repetition.
    pub fn field_access(&self, table: u32, field: u32) -> u8 {
        let field = crate::split_rep_key(field).0;
        if fmp12::graph::external_source(table).is_some() {
            if let Some(a) = self.origin_access(table, field) {
                return a;
            }
            let set = self.foreign(table).unwrap_or(self).set();
            let id = fmp12::graph::native_id(table);
            return set.map_or(security::VIEW_ONLY, |s| {
                s.field(id, field).min(security::VIEW_ONLY)
            });
        }
        self.set()
            .map_or(security::MODIFIABLE, |s| s.field(table, field))
    }

    /// Whether the account may type into `field` of `record`.
    pub fn can_edit_field(&self, table: u32, record: usize, field: u32) -> bool {
        self.edit_denied(table, record, &[field]).is_none()
    }

    /// Whether the value of `field` of `record` may be shown (FileMaker
    /// draws `<No Access>` otherwise). A global field is no part of the
    /// record: only a table that cannot be viewed at all hides it. On a
    /// layout that gives no access to records, nothing may be shown.
    pub fn can_see(&self, table: u32, record: usize, field: u32) -> bool {
        !self.blind() && self.may_read(table, record, field)
    }

    /// [`Database::can_see`] whatever the layout: what a calculation reads
    /// (Claris help, « Editing layouts privileges »: a layout protects what
    /// it shows, not other uses of the data).
    fn may_read(&self, table: u32, record: usize, field: u32) -> bool {
        if !self.opens(table, field) {
            return false;
        }
        if fmp12::graph::external_source(table).is_none()
            && self.table(table).is_some_and(|t| t.is_global(field))
        {
            return !self.unseen_table(table);
        }
        self.can(Action::View, table, Some(record))
    }

    /// Whether who reads now may read `field` at all: what it is not
    /// refused to the account, to the file's own work nor to a
    /// calculation field.
    pub(crate) fn opens(&self, table: u32, field: u32) -> bool {
        for_file()
            || FOR_CALC.with(|n| n.get() > 0)
            || self.field_access(table, field) != security::NO_ACCESS
    }

    /// Whether the account views only some records of `table`.
    pub(crate) fn limits_view(&self, table: u32) -> bool {
        self.guarded(table) && (self.set()).is_some_and(|s| s.table(table).view == Level::Limited)
    }

    /// Whether a field looked up by name (GetField, Evaluate, GetNthRecord,
    /// ExecuteSQL) is refused, in a calculation field too (🔸 there: what
    /// FileMaker 26 lets one read was seen for plain references only).
    pub(crate) fn refuses(&self, table: u32, field: u32) -> bool {
        !for_file() && self.field_access(table, field) == security::NO_ACCESS
    }

    /// Whether the account views no record of `table`, one of this file's.
    pub(crate) fn unseen_table(&self, table: u32) -> bool {
        !for_file()
            && fmp12::graph::external_source(table).is_none()
            && (self.set()).is_some_and(|s| s.table(table).view == Level::No)
    }

    /// Whether reads of this file's `table` are checked: not for the file,
    /// nor with full access. (Another file's view has nothing to hide:
    /// [`Database::into_external`].)
    fn guarded(&self, table: u32) -> bool {
        !for_file() && !self.full_access() && fmp12::graph::external_source(table).is_none()
    }

    /// Record `record` is open: the account made it, or a change of it was
    /// allowed (the caller checked). What a full-access script opens gives
    /// the account nothing.
    pub fn hold(&mut self, table: u32, record: usize) {
        if self.guarded(table)
            && let Some(id) = self.id_of(table, record)
        {
            self.access.open.insert((table, id));
        }
    }

    /// Record `record` is committed or reverted.
    pub fn release(&mut self, table: u32, record: usize) {
        if let Some(id) = self.id_of(table, record) {
            self.access.open.remove(&(table, id));
        }
    }

    fn id_of(&self, table: u32, record: usize) -> Option<u32> {
        Some(self.table(table)?.records.get(record)?.id)
    }

    /// Whether a value is hidden from who reads it now.
    pub(crate) fn hides(&self, table: u32, record: usize, field: u32) -> bool {
        self.guarded(table) && !self.may_read(table, record, field)
    }

    /// Whether a value reads empty now: a hidden one, but an unstored
    /// calculation of a hidden record is evaluated, and finds nothing but
    /// empty fields there (FileMaker 26).
    pub(crate) fn reads_empty(&self, table: u32, record: usize, field: u32) -> bool {
        self.hides(table, record, field)
            && !(self.opens(table, field)
                && !self.is_stored(table, field)
                && (self.table(table).and_then(|t| t.field(field)))
                    .is_some_and(|f| f.calc.is_some()))
    }

    /// Whether relationship `rel` works for who reads now: both match
    /// fields of each criterion can be viewed (Claris help, « Editing
    /// record access privileges »).
    pub(crate) fn follows(&self, rel: &fmp12::graph::Relationship) -> bool {
        let seen = |to: u32, f: u32| self.table_of(to).is_none_or(|t| self.opens(t.id, f));
        rel.predicates.iter().all(|p| {
            p.op == fmp12::graph::JoinOp::Cartesian
                || seen(rel.left, p.left_field) && seen(rel.right, p.right_field)
        })
    }

    /// Takes out the `records` of `table` the account may not view, as
    /// FileMaker does from every found set (same page).
    pub fn retain_viewable(&self, table: u32, records: &mut Vec<usize>) {
        if for_file() || self.full_access() && fmp12::graph::external_source(table).is_none() {
            return;
        }
        records.retain(|&r| self.can(Action::View, table, Some(r)));
    }

    /// The value to show, print or export: [`Database::value_in`], `None`
    /// where the account may not see it. What only computes with a value
    /// (finds, sorts, calculations) reads `value_in`, empty there.
    pub fn shown_value(
        &self,
        table: u32,
        record: usize,
        field: u32,
        rep: u32,
        found: Option<crate::FoundSet>,
    ) -> Option<Value> {
        self.can_see(table, record, field)
            .then(|| self.value_in(table, record, field, rep, found))
    }

    /// Value list access: a list with no access shows no values.
    pub fn value_list_access(&self, list: u32) -> u8 {
        self.set()
            .map_or(security::MODIFIABLE, |s| s.value_list(list))
    }

    /// Layout access: a layout with no access is not listed.
    pub fn layout_access(&self, layout: u32) -> u8 {
        self.set()
            .map_or(security::MODIFIABLE, |s| s.layout(layout))
    }

    /// Records through a layout (view only: no editing on it).
    pub fn layout_records(&self, layout: u32) -> u8 {
        self.set()
            .map_or(security::MODIFIABLE, |s| s.layout_records(layout))
    }

    /// Script access: a script with no access is not listed or run.
    pub fn script_access(&self, script: u32) -> u8 {
        self.set()
            .map_or(security::MODIFIABLE, |s| s.script(script))
    }

    /// The error of the last action the privileges refused (and forgets it).
    pub fn last_denied(&mut self) -> Option<u32> {
        self.access.denied.take()
    }

    /// Why setting `fields` (field or repetition keys) of `record` is
    /// refused, if it is. Global fields are no part of the record: SEC-02
    /// §2.1, [Read-Only Access] writes them.
    pub fn edit_denied(&self, table: u32, record: usize, fields: &[u32]) -> Option<u32> {
        if fields
            .iter()
            .any(|f| self.field_access(table, *f) != security::MODIFIABLE)
        {
            return Some(FIELD_DENIED);
        }
        let globals = !fields.is_empty()
            && self
                .table(table)
                .is_some_and(|t| fields.iter().all(|f| t.is_global(*f)));
        (!globals && !self.can(Action::Edit, table, Some(record))).then_some(RECORD_DENIED)
    }

    /// [`Database::edit_denied`], kept for [`Database::last_denied`]:
    /// whether the change is refused.
    pub(crate) fn refuse_edit(&mut self, table: u32, record: usize, fields: &[u32]) -> bool {
        let code = self.edit_denied(table, record, fields);
        if code.is_some() {
            self.access.denied = code;
        }
        code.is_some()
    }

    /// CAL-30 `Get` values of the logged-in account, by cal01's rules:
    /// the name as typed (`[Guest]` for the guest), its type, its set's
    /// name (English for the standard sets) and sorted keywords, the days
    /// left on its password. A full-access script's Current… values are
    /// the script's (`script`'s environment); AccountGroupName and
    /// SessionIdentifier are cal01's (empty for a local file).
    pub(crate) fn account_flag(&self, flag: &str) -> Option<Value> {
        let s = self.access.session.as_ref()?;
        let guest = s.account_id() == fmstore::accounts::GUEST;
        let set = s.privileges();
        Some(match flag.to_ascii_lowercase().as_str() {
            "accountname" if guest => Value::text(cal01::GUEST_ACCOUNT_NAME),
            "accountname" => Value::text(s.account_name()),
            "accounttype" => Value::text(cal01::account_type(guest)),
            "accountprivilegesetname" | "currentprivilegesetname" => {
                Value::text(cal01::privilege_set_get_name(set.id, &set.name))
            }
            "accountextendedprivileges" | "currentextendedprivileges" | "extendedprivileges" => {
                Value::text(cal01::extended_privileges_get(s.extended()))
            }
            "accountpassworddaysremaining" => {
                let elapsed = self
                    .access
                    .security
                    .as_ref()
                    .and_then(|sec| sec.account(s.account_id()))
                    .map_or(0, |a| {
                        stamp_secs(&security::Stamp::now(0)) - stamp_secs(&a.stamp)
                    });
                Value::int(cal01::password_days_remaining(
                    u32::from(set.expire_days),
                    elapsed,
                ))
            }
            _ => return None,
        })
    }

    /// CAL-30 §2.3, inside a full-access script: [Full Access]'s keywords.
    pub fn full_access_extended(&self) -> String {
        let k: Vec<&str> = self.access.security.as_ref().map_or(vec![], |sec| {
            sec.extended
                .iter()
                .filter(|e| e.sets.contains(&1))
                .map(|e| e.keyword.as_str())
                .collect()
        });
        cal01::extended_privileges_get(&k)
    }
}

/// A password-set time as seconds (UTC, CAL-15 day serials).
fn stamp_secs(s: &security::Stamp) -> i64 {
    let day = cal15::cal::serial(i64::from(s.year), i64::from(s.month), i64::from(s.day));
    day * 86_400 + i64::from(s.seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> fmp12::File {
        fmp12::File::from_bytes(include_bytes!("../../fmp12/assets/blank.fmp12").to_vec()).unwrap()
    }

    /// The name of [Accès en lecture seule] (set 3) in the file.
    fn ro_set(db: &Database) -> String {
        db.privilege_sets
            .iter()
            .find(|p| p.id == 3)
            .unwrap()
            .name
            .clone()
    }

    /// A blank file with "clerk" (view only, no export) and "ro" ([Read-Only Access]).
    fn protected() -> fmp12::File {
        let f = blank();
        let s = Security::load(&f).unwrap();
        let admin = s.login("Admin", "").unwrap();
        let mut new = s.clone();
        let mut set = new.sets[1].clone();
        set.name = "Clerks".into();
        set.set_flag(security::flag::EXPORT, false);
        set.records = Some(security::RecordAccess {
            delete: Level::No,
            ..security::RecordAccess::ALL
        });
        let t = fmp12::schema::tables(&f).unwrap()[0].id;
        let mut ta = security::TableAccess {
            access: security::RecordAccess {
                delete: Level::No,
                ..security::RecordAccess::ALL
            },
            ..Default::default()
        };
        ta.fields.insert(1, security::VIEW_ONLY);
        set.tables.insert(t, ta);
        let id = new.add_set(set);
        new.add_account(security::Account::new("clerk", "test123", id));
        new.add_account(security::Account::new("ro", "test123", 3));
        let a = new.accounts.iter_mut().find(|a| a.name == "Admin").unwrap();
        a.set_password("test123");
        fmp12::File::from_bytes(security::save(&f, &admin, &new).unwrap()).unwrap()
    }

    #[test]
    fn protected_files_need_credentials() {
        let f = protected();
        assert!(matches!(
            Database::load(&f),
            Err(fmp12::Error::LoginRequired)
        ));
        // [Guest] is inactive in the blank file: no guest login.
        assert!(matches!(
            Database::load_as_guest(&f),
            Err(fmp12::Error::Login(security::LoginError::Inactive))
        ));
        assert!(matches!(
            Database::load_as(&f, "clerk", "wrong"),
            Err(fmp12::Error::Login(security::LoginError::Invalid))
        ));
        let db = Database::load_as(&f, "Admin", "test123").unwrap();
        assert!(db.full_access());
        // The blank file logs in by itself, as Admin.
        let db = Database::load(&blank()).unwrap();
        assert_eq!(db.session().unwrap().account_name(), "Admin");
    }

    /// An account that must change its password opens the file only with
    /// a new one, which the saved file keeps (FileMaker's change dialog).
    #[test]
    fn must_change_password_at_login() {
        let f = blank();
        let s = Security::load(&f).unwrap();
        let admin = s.login("Admin", "").unwrap();
        let mut new = s.clone();
        let mut carol = security::Account::new("carol", "test123", 2);
        carol.must_change = true;
        new.add_account(carol);
        let f = fmp12::File::from_bytes(security::save(&f, &admin, &new).unwrap()).unwrap();
        assert!(matches!(
            Database::load_as(&f, "carol", "test123"),
            Err(fmp12::Error::Login(security::LoginError::MustChange))
        ));
        assert!(Database::load_changing_password(&f, "carol", "wrong", "test456").is_err());
        let db = Database::load_changing_password(&f, "carol", "test123", "test456").unwrap();
        let out = fmp12::File::from_bytes(db.save(&f).unwrap()).unwrap();
        assert!(Security::check(&out).unwrap().is_empty());
        assert!(Database::load_as(&out, "carol", "test456").is_ok());
    }

    /// SEC-01 v1.2: L15, Re-Login with a wrong password gives 212 and the
    /// session keeps its account; L20, a read-only file gives 6 to every
    /// account step and changes nothing.
    #[test]
    fn relogin_once_and_read_only_file() {
        let f = protected();
        let mut db = Database::load_as(&f, "Admin", "test123").unwrap();
        assert_eq!(db.relogin("ro", "wrong"), Err(NO_ACCOUNT));
        assert_eq!(db.session().unwrap().account_name(), "Admin");
        db.access.read_only = true;
        let before = db.security().cloned();
        assert_eq!(
            db.add_account("k9", "x", &ro_set(&db), false),
            Err(READ_ONLY)
        );
        assert_eq!(db.delete_account("ro"), Err(READ_ONLY));
        assert_eq!(db.reset_account_password("ro", "x", false), Err(READ_ONLY));
        assert_eq!(db.enable_account("ro", true), Err(READ_ONLY));
        assert_eq!(db.enable_account("ro", false), Err(READ_ONLY));
        assert_eq!(db.change_password("test123", "x"), Err(READ_ONLY));
        assert_eq!(db.security().cloned(), before);
        assert!(db.access.pending.is_empty());
        assert_eq!(db.relogin("ro", "test123"), Ok(()));
    }

    /// SEC-01 v1.4 L25: Re-Login to an inactive account gives 210 with its
    /// right or a wrong password (the state is checked first); a wrong
    /// password or an unknown name 212; the session keeps its account.
    /// L26: on a read-only file 6 comes last: 9 (no privilege) before 5
    /// (empty name), 5 and 212 (unknown name) before 6.
    #[test]
    fn v14_relogin_inactive_and_read_only_order() {
        let f = protected();
        let mut db = Database::load_as(&f, "Admin", "test123").unwrap();
        assert_eq!(db.enable_account("ro", false), Ok(()));
        assert_eq!(db.relogin("ro", "test123"), Err(210));
        assert_eq!(db.relogin("ro", "wrong"), Err(210));
        assert_eq!(db.relogin("clerk", "wrong"), Err(NO_ACCOUNT));
        assert_eq!(db.relogin("nobody", "test123"), Err(NO_ACCOUNT));
        assert_eq!(db.session().unwrap().account_name(), "Admin");
        assert_eq!(db.enable_account("ro", true), Ok(()));

        db.access.read_only = true;
        let before = db.security().cloned();
        let ro_set = &ro_set(&db);
        assert_eq!(db.add_account("", "x", ro_set, false), Err(INVALID));
        assert_eq!(db.add_account("zz1", "x", ro_set, false), Err(READ_ONLY));
        assert_eq!(db.delete_account("zz1"), Err(NO_ACCOUNT));
        assert_eq!(db.relogin("ro", "test123"), Ok(()));
        assert_eq!(db.add_account("zz2", "x", ro_set, false), Err(PRIVILEGES));
        assert_eq!(db.add_account("", "x", ro_set, false), Err(PRIVILEGES));
        assert_eq!(db.delete_account("clerk"), Err(PRIVILEGES));
        assert_eq!(db.delete_account("nobody"), Err(PRIVILEGES));
        assert_eq!(db.enable_account("clerk", false), Err(PRIVILEGES));
        assert_eq!(db.security().cloned(), before);
    }

    /// SEC-01 v1.5 L28: on a writable file, without the « manage
    /// accounts » privilege, Delete Account gives 9 even for an unknown
    /// name; with full access an unknown name gives 212.
    #[test]
    fn v15_delete_account_privilege_before_name() {
        let f = protected();
        let mut db = Database::load_as(&f, "ro", "test123").unwrap();
        assert_eq!(db.delete_account("nope"), Err(PRIVILEGES));
        assert_eq!(db.delete_account("clerk"), Err(PRIVILEGES));
        let mut db = Database::load_as(&f, "Admin", "test123").unwrap();
        assert_eq!(db.delete_account("nope"), Err(NO_ACCOUNT));
    }

    /// SEC-01 v1.3 L23: an account added now has key `0A` in local time
    /// (the engine's clock: calc's offset from UTC).
    #[test]
    fn v13_set_time_is_local() {
        let f = protected();
        let mut db = Database::load_as(&f, "Admin", "test123").unwrap();
        let utc = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let local = utc + calc::functions::utc_offset_secs();
        assert_eq!(db.add_account("k9", "x", &ro_set(&db), false), Ok(()));
        let s = db.security().unwrap().account_named("k9").unwrap().stamp;
        let want = security::Stamp::at(local, 0);
        let secs = |s: &security::Stamp| {
            cal15::cal::serial(i64::from(s.year), i64::from(s.month), i64::from(s.day)) * 86_400
                + i64::from(s.seconds)
        };
        assert!((secs(&s) - secs(&want)).abs() <= 5, "{s:?} {want:?}");
    }

    #[test]
    fn privileges_are_enforced() {
        let f = protected();
        let mut db = Database::load_as(&f, "clerk", "test123").unwrap();
        let t = db.tables[0].id;
        assert!(!db.can_export() && db.can_print());
        assert!(db.can(Action::Create, t, None));
        let r = db.new_record(t).unwrap();
        assert!(!db.can(Action::Delete, t, Some(r)));
        assert!(db.delete_record(t, r).is_empty(), "delete denied");
        assert_eq!(db.last_denied(), Some(RECORD_DENIED));
        assert!(!db.can_edit_field(t, r, 1) && db.can_edit_field(t, r, 2));
        assert_eq!(
            db.eval_source(
                "Get ( AccountName ) & \"|\" & Get ( AccountPrivilegeSetName )",
                t,
                0,
                Some(r)
            )
            .to_text(),
            "clerk|Clerks"
        );

        let mut ro = Database::load_as(&f, "ro", "test123").unwrap();
        assert!(ro.new_record(t).is_none());
        assert_eq!(ro.last_denied(), Some(RECORD_DENIED));
        assert_eq!(
            ro.eval_source("Get ( AccountPrivilegeSetName )", t, 0, None)
                .to_text(),
            "[Read-Only Access]"
        );
    }

    /// An account of a copy of [Read-Only Access] changed by `change`.
    fn access(change: impl FnOnce(&mut fmp12::security::PrivilegeSet)) -> crate::Access {
        use fmp12::security::{Account, Security};
        let blank = include_bytes!("../../fmp12/assets/blank.fmp12").to_vec();
        let mut sec = Security::load(&fmp12::File::from_bytes(blank).unwrap()).unwrap();
        let mut set = sec.sets[2].clone();
        change(&mut set);
        let id = sec.add_set(set);
        sec.add_account(Account::new("v", "test123", id));
        crate::Access {
            session: Some(sec.login("v", "test123").unwrap()),
            ..Default::default()
        }
    }

    /// `sample`, its fields' access for table T changed.
    fn seen_by(fields: &[(u32, u8)], records: security::RecordAccess) -> Database {
        let mut db = crate::tests::sample();
        db.access = access(|s| {
            let t = security::TableAccess {
                access: records,
                fields: fields.iter().copied().collect(),
                ..Default::default()
            };
            s.tables.insert(crate::tests::T, t);
        });
        db
    }

    /// SEC-02 §2.4: every path that changes records without [`Database::set_values`]
    /// leaves them as they were (modification counts too) and gives 200;
    /// §2.1: the global fields can be written.
    #[test]
    fn read_only_account_changes_no_record() {
        use crate::export::Format;
        use crate::import::{Mapping, Mode, Options, import};
        use crate::replace::{FindReplace, Hit, ReplaceWith, replace_all, replace_field_contents};
        use crate::tests::{CITY, NAME, T};
        let mut db = crate::tests::sample();
        db.access = access(|_| {});
        let before = format!("{:?}", db.tables);
        let all: Vec<usize> = (0..5).collect();
        let with = ReplaceWith::Value("x".into());
        for auto in [true, false] {
            let n = replace_field_contents(&mut db, T, &all, CITY, &with, auto);
            assert_eq!((n, db.last_denied()), (Ok(0), Some(RECORD_DENIED)));
        }
        let fr = FindReplace {
            find: "Rome".into(),
            replace: "x".into(),
            ..Default::default()
        };
        assert_eq!(replace_all(&mut db, T, &all, &[CITY], &fr), 0);
        let hit = Hit {
            pos: 0,
            field: CITY,
            range: 0..4,
        };
        assert!(!crate::replace::replace_hit(&mut db, T, &all, &fr, &hit));
        db.last_denied();
        db.relookup(T, &all, NAME);
        assert_eq!(db.last_denied(), Some(RECORD_DENIED));
        assert!(db.delete_records(T, &all).is_empty());
        db.last_denied();
        let update = |add_remaining| Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining,
        };
        let replace = |add_remaining| Mode::Replace { add_remaining };
        for mode in [
            Mode::Add,
            update(true),
            update(false),
            replace(true),
            replace(false),
        ] {
            for auto_enter in [true, false] {
                let o = Options {
                    format: Format::Csv,
                    mapping: Mapping::ByOrder(vec!["Name".into(), "City".into()]),
                    mode: mode.clone(),
                    auto_enter,
                    ..Default::default()
                };
                let rows = vec![vec!["Ada".to_string(), "Lyon".to_string()]];
                match import(&mut db, T, &all, rows, &o) {
                    Ok(r) => assert_eq!((r.skipped, r.updated.len()), (1, 0), "{mode:?}"),
                    Err(e) => assert_eq!(e, DENIED_MESSAGE),
                }
                assert_eq!(db.last_denied(), Some(RECORD_DENIED), "{mode:?}");
            }
        }
        assert_eq!(format!("{:?}", db.tables), before);

        // §2.1: « accès en écriture à toutes les rubriques de type Global ».
        let g = crate::tests::NOTE;
        let f = db.tables[0].fields.iter_mut().find(|f| f.id == g).unwrap();
        let global = f.def.store_options().with_global(true);
        f.def.options.splice(2.., global.bytes().iter().copied());
        assert!(db.tables[0].is_global(g) && db.can_edit_field(T, 0, g));
        db.set_values(T, 0, &[(g, "typed".into())]);
        assert_eq!(
            (db.last_denied(), &*db.tables[0].globals[&g]),
            (None, "typed")
        );
        db.set_values(T, 0, &[(g, "no".into()), (CITY, "no".into())]);
        assert_eq!(db.last_denied(), Some(RECORD_DENIED));
    }

    /// SEC-02 §2.5: a view-only field, its repetitions too, is changed by
    /// no path (201).
    #[test]
    fn view_only_field_is_never_changed() {
        use crate::export::Format;
        use crate::import::{Mapping, Options, import};
        use crate::replace::{ReplaceWith, replace_field_contents};
        use crate::tests::{CITY, T};
        let fields = [(CITY, security::VIEW_ONLY)];
        let mut db = seen_by(&fields, security::RecordAccess::ALL);
        let before = format!("{:?}", db.tables);
        let with = ReplaceWith::Value("x".into());
        assert_eq!(
            replace_field_contents(&mut db, T, &[0], CITY, &with, false),
            Ok(0)
        );
        assert_eq!(db.last_denied(), Some(FIELD_DENIED));
        db.set_values(T, 0, &[(crate::rep_key(CITY, 2), "x".into())]);
        assert_eq!(db.last_denied(), Some(FIELD_DENIED));
        let o = Options {
            format: Format::Csv,
            mapping: Mapping::ByOrder(vec!["City".into()]),
            ..Default::default()
        };
        assert_eq!(format!("{:?}", db.tables), before);
        // FileMaker 26: the record is added, the field left empty.
        let r = import(&mut db, T, &[], vec![vec!["x".into()]], &o).unwrap();
        assert_eq!((r.added.len(), db.last_denied()), (1, None));
        let last = db.tables[0].records.last().unwrap();
        assert_eq!(last.values.get(&CITY), None);
    }

    /// SEC-02 §2.2, §2.5: what the account may not see is in no list, no
    /// search and no exported file; validation still knows the values.
    #[test]
    fn unseen_values_are_not_given_out() {
        use crate::export::{Format, Options, export};
        use crate::replace::{Direction, FindReplace, find_next};
        use crate::tests::{CITY, NAME, T};
        use fmp12::valuelists::{Source, ValueList};
        let all: Vec<usize> = (0..5).collect();
        let list = |id, source| ValueList {
            id,
            name: format!("L{id}"),
            source,
            raw: Vec::new(),
        };
        let field = |field| Source::Field {
            to: T,
            field,
            second: None,
            second_only: false,
            sort_by_second: false,
            related_from: None,
            resort: None,
        };
        let records = [
            security::RecordAccess::ALL,
            security::RecordAccess {
                view: Level::No,
                ..security::RecordAccess::ALL
            },
        ];
        for (records, fields) in [
            (records[0], vec![(CITY, security::NO_ACCESS)]),
            (records[1], vec![]),
        ] {
            let mut db = seen_by(&fields, records);
            db.value_lists = vec![list(1, field(CITY)), list(2, field(NAME))];
            assert_eq!(db.shown_value(T, 0, CITY, 1, None), None);
            assert_eq!(db.value(T, 0, CITY).to_text(), "");
            assert_eq!(db.tables[0].records[0].values[&CITY], "Rome");
            assert!(db.index_values(T, CITY).is_empty());
            assert!(db.completions(T, CITY, "R").is_empty());
            assert!(db.value_list_values(1).is_empty());
            assert_eq!(db.value_list_values_from(1, None).len(), 3);
            let fr = FindReplace {
                find: "Rome".into(),
                ..Default::default()
            };
            let hit = find_next(&db, T, &all, &[CITY], &fr, None, Direction::All);
            assert!(hit.is_none());
            for format in [Format::Csv, Format::Tab, Format::Merge, Format::Html] {
                let o = Options {
                    format,
                    ..Default::default()
                };
                let out = export(&db, T, &all, None, "x", &o).unwrap();
                let out = String::from_utf8_lossy(&out).into_owned();
                assert!(!out.contains("Rome"), "{format:?}: {out}");
                assert_eq!(out.contains("Ada"), !fields.is_empty(), "{format:?}");
            }
        }
        // « Accès refusé » on the list itself.
        let mut db = crate::tests::sample();
        db.value_lists = vec![list(1, Source::Custom("a\rb".into()))];
        db.access = access(|s| {
            s.set_item(security::VALUE_LISTS, Some(1), security::NO_ACCESS, 0);
        });
        assert!(db.value_list_values(1).is_empty());
        assert_eq!(db.value_list_values_from(1, None), ["a", "b"]);
    }

    /// SEC-02 §2.1: « Gérer la base de données… » is [Full Access]'s.
    #[test]
    fn schema_needs_full_access() {
        let mut f = protected();
        let mut ro = Database::load_as(&f, "ro", "test123").unwrap();
        let before = f.bytes().to_vec();
        let e = ro.add_table(&mut f, "New").unwrap_err();
        assert_eq!(e.to_string(), DENIED_MESSAGE);
        assert!(ro.reload_schema(&mut f, before.clone()).is_err());
        assert_eq!(*f.bytes(), before[..]);
        let mut admin = Database::load_as(&f, "Admin", "test123").unwrap();
        assert!(admin.add_table(&mut f, "New").is_ok());
    }

    /// CAL-30 §3 through the engine: G01–G04, G10–G12, G16, G17.
    #[test]
    fn cal30_session_gets() {
        let f = protected();
        let row = "Get ( AccountName ) & \"|\" & Get ( AccountType ) & \"|\" & Get ( AccountPrivilegeSetName ) & \"|\" & Get ( CurrentPrivilegeSetName ) & \"|\" & Get ( AccountExtendedPrivileges ) & \"|\" & Get ( AccountPasswordDaysRemaining ) & \"|\" & Get ( AccountGroupName ) & Get ( SessionIdentifier )";
        let t = |db: &mut Database| {
            let t = db.tables[0].id;
            db.eval_source(row, t, 0, None).to_text()
        };
        let mut admin = Database::load_as(&f, "ADMIN", "test123").unwrap();
        let mut ro = Database::load_as(&f, "ro", "test123").unwrap();
        let mut clerk = Database::load_as(&f, "Clerk", "test123").unwrap();
        // The keywords of each set as the file has them, sorted (§2.3).
        let kw = |db: &Database| cal01::extended_privileges_get(db.session().unwrap().extended());
        let (ka, kr, kc) = (kw(&admin), kw(&ro), kw(&clerk));
        assert_eq!(
            t(&mut admin),
            format!("ADMIN|FileMaker File|[Full Access]|[Full Access]|{ka}|-1|")
        );
        assert_eq!(
            t(&mut ro),
            format!("ro|FileMaker File|[Read-Only Access]|[Read-Only Access]|{kr}|-1|")
        );
        assert_eq!(
            t(&mut clerk),
            format!("Clerk|FileMaker File|Clerks|Clerks|{kc}|-1|")
        );
        let mut sorted: Vec<&str> = kr.split('\r').collect();
        sorted.sort_unstable();
        assert_eq!(sorted.join("\r"), kr);
        // G12: 32 upper-case hexadecimal digits.
        let tid = admin.tables[0].id;
        let id = admin
            .eval_source("Get ( PersistentID )", tid, 0, None)
            .to_text();
        assert!(id.len() == 32 && id.chars().all(|c| matches!(c, '0'..='9' | 'A'..='F')));
        // G16, G17: the guest is not reached by name.
        for n in ["[Guest]", "[Invité]"] {
            assert_eq!(admin.relogin(n, ""), Err(NO_ACCOUNT), "{n}");
            assert_eq!(admin.enable_account(n, true), Err(NO_ACCOUNT), "{n}");
        }
        // G04: the guest.
        let s = Security::load(&f).unwrap();
        let session = s.login("Admin", "test123").unwrap();
        let mut new = s.clone();
        new.accounts[0].active = true;
        let g = fmp12::File::from_bytes(security::save(&f, &session, &new).unwrap()).unwrap();
        let mut guest = Database::load_as_guest(&g).unwrap();
        let kg = kw(&guest);
        assert_eq!(
            t(&mut guest),
            format!("[Guest]|Guest|[Read-Only Access]|[Read-Only Access]|{kg}|-1|")
        );
    }

    /// [`limit`] of `sample`'s People to view.
    fn view_limit(db: &Database, src: &str) -> security::Limit {
        let names = fmp12::calc::FileNames {
            tables: db.tables.iter().map(crate::Table::schema).collect(),
            occurrences: db.occurrences.clone(),
            custom_functions: Vec::new(),
        };
        security::limit(src, crate::tests::T, &names).unwrap()
    }

    /// Whether calculation field `f` is stored.
    fn keep(f: &mut crate::Field, stored: bool) {
        let o = f.def.store_options().with_unstored(!stored);
        f.def.options.splice(2.., o.bytes().iter().copied());
    }

    /// `sample`, an unstored calculation of City added, seen by an account
    /// that may not view the field City (`by_field`), or the records of Rome.
    fn romans_hidden(by_field: bool) -> (Database, u32) {
        use crate::tests::{CITY, T};
        let mut db = crate::tests::sample();
        let calc = 60;
        let mut f = crate::tests::field(calc, "Calc", 2, 1);
        f.calc = Some("${City} & \"!\"".into());
        keep(&mut f, false);
        db.tables[0].fields.push(f);
        let limit = view_limit(&db, "People::City ≠ \"Rome\"");
        db.access = access(|s| {
            let mut t = security::TableAccess {
                access: security::RecordAccess::ALL,
                ..Default::default()
            };
            if by_field {
                t.fields.insert(CITY, security::NO_ACCESS);
            } else {
                t.access.view = Level::Limited;
                t.limits[Action::View as usize] = Some(limit);
            }
            s.tables.insert(T, t);
        });
        (db, calc)
    }

    /// GAPS §14: neither a find, a sort, a summary, a calculation nor
    /// ExecuteSQL tells what the account may not see. Records it may not
    /// view are in no found set and no summary (Claris help, « Editing
    /// record access privileges »). A full-access script sees everything.
    #[test]
    fn hidden_values_cannot_be_deduced() {
        use crate::tests::{AMOUNT, CITY, NAME, T, summary_field};
        use crate::{Order, Request, find, sort};
        use fmp12::schema::SummaryOp;
        let req = |field, c: &str, omit| Request {
            criteria: vec![(field, c.to_string())],
            omit,
        };
        for by_field in [true, false] {
            let (mut db, calc) = romans_hidden(by_field);
            let count = summary_field(&mut db, SummaryOp::Count, CITY);
            let total = summary_field(&mut db, SummaryOp::Total, AMOUNT);
            let text = |db: &Database, src: &str, r| db.eval_source(src, T, T, Some(r)).to_text();
            // FileMaker 26 (account « alice »): `?` naming the denied field,
            // the visible rows otherwise.
            let sql = "ExecuteSQL ( \"SELECT Name, City FROM People\" ; \",\" ; \"/\" )";
            let where_sql =
                "ExecuteSQL ( \"SELECT COUNT(*) FROM People WHERE City = 'Rome'\" ; \"\" ; \"\" )";
            // The account, then a full-access script, then the account.
            for full in [false, true, false] {
                db.access.elevated = full;
                let found = |f| find(&db, T, &[req(f, "Rome", false)]).map_err(|e| e.code());
                let all = Ok(vec![0, 2, 4]);
                let no = if by_field { Err(400) } else { Err(401) };
                assert_eq!(found(CITY), if full { all.clone() } else { no });
                // The calculation field's own access decides.
                let of_calc = if full || by_field { all } else { Err(401) };
                assert_eq!(found(calc), of_calc);
                let mut others = find(&db, T, &[req(NAME, "zz", true), req(NAME, "*", false)])
                    .unwrap_or_default();
                others.sort_unstable();
                let mut found: Vec<usize> = (0..5).collect();
                sort(&db, T, &mut found, &[(CITY, Order::Ascending)]);
                let sum = |f| db.value(T, 1, f).to_text();
                let got = (
                    text(&db, "City & Calc & GetNthRecord ( City ; 3 )", 0),
                    text(&db, where_sql, 1),
                    (sum(count), sum(total)),
                );
                if full {
                    assert_eq!(others, [0, 1, 2, 3, 4]);
                    assert_eq!(found, [3, 1, 0, 2, 4]);
                    let all = (
                        "RomeRome!Rome".into(),
                        "3".into(),
                        ("5".into(), "100".into()),
                    );
                    assert_eq!(got, all);
                    continue;
                }
                assert_eq!(text(&db, "Length ( City )", 0), "0");
                assert_eq!(text(&db, "GetNthRecord ( City ; 3 )", 0), "?");
                if by_field {
                    assert_eq!(others, [0, 1, 2, 3, 4]);
                    assert_eq!(found, [0, 1, 2, 3, 4], "nothing to sort by");
                    assert_eq!(got.0, "Rome!?");
                    assert_eq!((&*got.1, text(&db, sql, 1)), ("?", "?".into()));
                    assert_eq!(got.2.1, "100");
                    assert_eq!(text(&db, "GetField ( \"City\" )", 0), "?");
                    let e = "EvaluationError ( Evaluate ( \"City\" ) )";
                    assert_eq!(text(&db, e, 0), "102");
                    let mut db = db.clone();
                    let t = db.tables.iter_mut().find(|t| t.id == T).unwrap();
                    let f = t.fields.iter_mut().find(|f| f.id == calc).unwrap();
                    f.calc = Some("GetField ( \"City\" )".into());
                    assert_eq!(db.value(T, 0, calc).to_text(), "?");
                } else {
                    assert_eq!(others, [1, 3]);
                    assert_eq!(found, [3, 1, 0, 2, 4], "hidden records last");
                    assert_eq!(got.0, "!?", "the calculation of an empty record");
                    assert_eq!(got.1, "0");
                    assert_eq!(got.2.1, "60");
                    assert_eq!(text(&db, sql, 1), "Bob \"B\",Paris/Di,Oslo");
                    let edit = [(NAME, "x".to_string())];
                    let mut db = db.clone();
                    db.set_values(T, 0, &edit);
                    assert_eq!(db.last_denied(), Some(RECORD_DENIED));
                    assert_eq!(db.duplicate_record(T, 0), None);
                    assert_eq!(db.last_denied(), Some(RECORD_DENIED));
                    // A record it makes is filled in before it is judged.
                    let r = db.new_record(T).unwrap();
                    db.set_values(T, r, &[(CITY, "Rome".into())]);
                    db.set_values(T, r, &edit);
                    assert_eq!(db.last_denied(), None);
                    assert_eq!(db.value(T, r, NAME).to_text(), "x");
                    db.assign_serials(T, r, crate::When::Commit);
                    assert_eq!(db.value(T, r, NAME).to_text(), "");
                }
                assert_eq!(got.2.0, if by_field { "0" } else { "2" });
                assert_eq!(text(&db, "Get ( RecordAccess )", 1), "2");
            }
        }
    }

    /// A record privilege's calculation that asks for the access it
    /// decides ends, and gives none.
    #[test]
    fn a_limit_on_the_record_access_ends() {
        use crate::tests::T;
        let (mut db, _) = romans_hidden(false);
        let limit = view_limit(&db, "Get ( RecordAccess ) > 0");
        db.access = access(|s| {
            let mut t = security::TableAccess {
                access: security::RecordAccess::ALL,
                ..Default::default()
            };
            t.access.view = Level::Limited;
            t.access.edit = Level::No;
            t.limits[Action::View as usize] = Some(limit);
            s.tables.insert(T, t);
        });
        assert!(!db.can(Action::View, T, Some(1)));
        assert_eq!(db.value(T, 1, crate::tests::NAME).to_text(), "");
    }

    /// Stored and auto-enter calculations are the file's: made by an
    /// account that may not see what they read, they hold the real values;
    /// validation checks those too. Once kept, a result is as visible as
    /// its own field.
    #[test]
    fn kept_results_are_never_made_of_hidden_values() {
        use crate::tests::{AMOUNT, CITY, NOTE, T};
        let (mut db, calc) = romans_hidden(true);
        for r in 0..5 {
            db.settle(T, r);
        }
        // Calc again, stored this time, of a visible and a hidden field.
        let i = db.tables[0].fields.iter().position(|f| f.id == calc);
        let f = &mut db.tables[0].fields[i.unwrap()];
        f.calc = Some("${City} & ${Amount}".into());
        keep(f, true);
        let note = &mut db.tables[0].fields[4];
        note.auto_calc = Some("${City} & ${Amount}".into());
        db.recalc = Default::default();
        db.redefine(T, &[calc]);
        assert!(db.is_stored(T, calc), "the fixture's calculation is stored");
        db.set_values(T, 4, &[(AMOUNT, "7".into())]);
        assert_eq!(db.last_denied(), None);
        let rec = &db.tables[0].records[4].values;
        assert_eq!(rec[&calc], "Rome7");
        assert_eq!(rec[&NOTE], "Rome7");
        assert_eq!(db.value(T, 4, calc).to_text(), "Rome7");
        assert_eq!(db.value(T, 4, CITY).to_text(), "");
        db.tables[0].fields[1].validation_calc = Some("${City} = \"Rome\"".into());
        db.tables[0].fields[1].def.options.resize(26, 0);
        assert!(db.validate(T, 4).is_empty());
    }

    /// Claris help, « Editing record access privileges »: a relationship
    /// works when both match fields can be viewed; no lookup through or
    /// from what cannot. The indexes and what is kept from one account do
    /// not serve the next.
    #[test]
    fn relationships_need_their_match_fields() {
        use crate::tests::{NAME, PETS, T};
        let mut db = crate::tests::sample();
        let see = |db: &Database| {
            // The second time through the index.
            db.related(T, 0, PETS);
            let of = db.related(T, 0, PETS);
            let n = db.eval_source("Count ( Pets::Pet )", T, T, Some(0));
            (of, n.to_text())
        };
        assert_eq!(see(&db), (vec![0, 1], "2".into()));
        let all = db.access.clone();
        for (table, field, records) in [(T, NAME, true), (PETS, 1, true), (PETS, 0, false)] {
            db.access = access(|s| {
                let mut t = security::TableAccess {
                    access: security::RecordAccess::ALL,
                    ..Default::default()
                };
                t.fields.insert(field, security::NO_ACCESS);
                if !records {
                    t.access.view = Level::No;
                }
                s.tables.insert(table, t);
            });
            let (of, n) = see(&db);
            assert!(of.is_empty() && (n.is_empty() || n == "0"), "{table} {n}");
            db.access.elevated = true;
            assert_eq!(see(&db), (vec![0, 1], "2".into()));
        }
        // Deleting still takes the related records with it.
        db.access.elevated = false;
        db.relationships[0].raw = vec![fmp12::graph::RIGHT_DELETE];
        db.access = all;
        db.access.session = access(|s| {
            let mut t = security::TableAccess {
                access: security::RecordAccess::ALL,
                ..Default::default()
            };
            t.fields.insert(NAME, security::NO_ACCESS);
            s.records = Some(t.access);
            s.tables.insert(T, t);
        })
        .session;
        assert_eq!(db.delete_records(T, &[0]).len(), 3);
    }

    /// FileMaker 26: Import leaves the mapped fields the account may not
    /// modify as they are, without an error, and matches no hidden record;
    /// Replace Field Contents changes the others and gives 201.
    #[test]
    fn import_and_replace_pass_over_what_is_denied() {
        use crate::import::{Mode, Options, import};
        use crate::replace::{ReplaceWith, replace_field_contents};
        use crate::tests::{AMOUNT, CITY, NAME, T};
        let rows = |r: &[[&str; 3]]| -> Vec<Vec<String>> {
            r.iter().map(|r| r.map(String::from).to_vec()).collect()
        };
        let names = [NAME, CITY, AMOUNT];
        let opts = |db: &Database, mode| Options {
            first_row_names: false,
            mapping: crate::import::Mapping::ByOrder(
                names
                    .iter()
                    .map(|&f| db.table(T).unwrap().field(f).unwrap().name.clone())
                    .collect(),
            ),
            mode,
            ..Default::default()
        };
        let update = Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining: false,
        };
        let all: Vec<usize> = (0..5).collect();
        // City is denied.
        let (mut db, _) = romans_hidden(true);
        let o = opts(&db, Mode::Add);
        let r = import(&mut db, T, &all, rows(&[["Zed", "Rome", "7"]]), &o).unwrap();
        assert_eq!((r.added.len(), db.last_denied()), (1, None));
        assert!(db.access.open.is_empty(), "committed");
        let v = &db.tables[0].records[5].values;
        assert_eq!((&*v[&NAME], v.get(&CITY), &*v[&AMOUNT]), ("Zed", None, "7"));
        let nice = ReplaceWith::Value("Nice".into());
        assert_eq!(
            replace_field_contents(&mut db, T, &all, CITY, &nice, true),
            Ok(0)
        );
        assert_eq!(db.last_denied(), Some(FIELD_DENIED));
        // The first record is hidden, the second is not.
        let (mut db, _) = romans_hidden(false);
        let name = |r: usize| db.tables[0].records[r].values[&NAME].clone();
        let two = rows(&[[&name(0), "Bari", "7"], [&name(1), "Bari", "8"]]);
        let o = opts(&db, update);
        let r = import(&mut db, T, &all, two, &o).unwrap();
        assert_eq!((r.updated.len(), r.added.len()), (1, 0));
        let city = |db: &Database, r: usize| db.tables[0].records[r].values[&CITY].clone();
        assert_eq!((&*city(&db, 0), &*city(&db, 1)), ("Rome", "Bari"));
        assert_eq!(
            replace_field_contents(&mut db, T, &all, CITY, &nice, true),
            Ok(2)
        );
        assert_eq!(db.last_denied(), Some(FIELD_DENIED));
        assert_eq!((&*city(&db, 0), &*city(&db, 1)), ("Rome", "Nice"));
    }

    /// Full access costs no more reads than no login at all.
    #[test]
    fn full_access_reads_no_more() {
        use crate::tests::{AMOUNT, CITY, T};
        let mut db = crate::tests::sample();
        for i in 0..40_000 {
            let t = &mut db.tables[0];
            let r = t.new_record();
            let r = &mut t.records[r].values;
            *r = [(CITY, format!("c{}", i % 10)), (AMOUNT, i.to_string())].into();
        }
        let work = |db: &Database| {
            let req = crate::Request {
                criteria: vec![(CITY, "c3".into())],
                omit: false,
            };
            let at = std::time::Instant::now();
            let reads = crate::work::reads(|| {
                let mut found = crate::find(db, T, &[req]).unwrap();
                crate::sort(db, T, &mut found, &[(AMOUNT, crate::Order::Descending)]);
                found.len()
            });
            (reads, at.elapsed())
        };
        let (none, before) = work(&db);
        let blank = fmp12::security::Security::load(&blank()).unwrap();
        db.access.session = blank.login("Admin", "").ok();
        assert!(db.access.session.is_some());
        let (full, after) = work(&db);
        assert_eq!(none, full);
        println!("40,000 records: no login {before:?}, full access {after:?}");
        db.access = access(|_| {});
        println!("read-only account {:?}", work(&db).1);
        let limit = view_limit(&db, "People::City ≠ \"c4\"");
        db.access = access(|s| {
            let mut t = security::TableAccess {
                access: security::RecordAccess::ALL,
                ..Default::default()
            };
            t.access.view = Level::Limited;
            t.limits[Action::View as usize] = Some(limit);
            s.tables.insert(T, t);
        });
        println!("limited by a calculation {:?}", work(&db).1);
    }
}
