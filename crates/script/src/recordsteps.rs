//! The record steps (SCR-14) through fmstore's rules
//! ([`fmstore::runtime::recordsteps`]): the engine's database, window
//! and open record as [`Records`].

use engine::Action;
use fmstore::privileges::RecordOp;
use fmstore::records::RecordError;
use fmstore::runtime::recordsteps::Records;

use crate::{Engine, Host, error};

pub(crate) struct Recs<'a> {
    pub e: &'a mut Engine,
    pub host: &'a mut dyn Host,
}

impl<'a> Recs<'a> {
    pub fn new(e: &'a mut Engine, host: &'a mut dyn Host) -> Recs<'a> {
        Recs { e, host }
    }
}

impl Recs<'_> {
    /// The found set without records that no longer exist.
    fn drop_missing(&mut self) {
        let table = Engine::context(self.host).0;
        let n = self.host.db().table(table).map_or(0, |t| t.records.len());
        let w = self.host.window();
        w.found.retain(|&r| r < n);
        w.current = w.current.min(w.found.len().saturating_sub(1));
    }
}

/// A record step's result as the engine's: 0 is `Ok`.
pub(crate) fn code(r: Result<u16, RecordError>) -> Result<(), u32> {
    match r {
        Ok(0) => Ok(()),
        Ok(c) => Err(c.into()),
        Err(_) => Err(error::RECORD_MISSING),
    }
}

impl Records for Recs<'_> {
    fn may(&mut self, op: RecordOp) -> Result<(), u16> {
        let (table, _, rec) = Engine::context(self.host);
        let (a, rec) = match op {
            RecordOp::Create => (Action::Create, None),
            RecordOp::Edit => (Action::Edit, rec),
            RecordOp::Delete => (Action::Delete, rec),
        };
        let db = self.host.db();
        let may = match (op, rec) {
            // With the related records that go with it.
            (RecordOp::Delete, Some(r)) => !db.deletable(table, &[r]).is_empty(),
            _ => db.can(a, table, rec),
        };
        if may {
            Ok(())
        } else {
            Err(engine::RECORD_DENIED as u16)
        }
    }

    fn commit(&mut self) -> Result<u16, RecordError> {
        Ok(self.e.commit(self.host).err().map_or(0, |c| c as u16))
    }

    fn has_record(&mut self) -> Result<bool, RecordError> {
        Ok(Engine::context(self.host).2.is_some())
    }

    /// The app's own open record counts as existing: a script's Revert
    /// leaves it to the app.
    fn open_state(&mut self) -> u8 {
        let (table, _, rec) = Engine::context(self.host);
        let open = self.e.opened(self.host.window().id);
        match open.iter().find(|o| (o.0, Some(o.1)) == (table, rec)) {
            Some((_, _, None)) => 1,
            _ if open.is_empty() => 0,
            _ => 2,
        }
    }

    /// The edit privilege, then REC-07 §2.5: 301 when another window
    /// holds the record ([`fmstore::transactions::Locks`]).
    fn lock(&mut self) -> Result<(), u16> {
        self.may(RecordOp::Edit)?;
        match Engine::context(self.host) {
            (table, _, Some(r)) => self.e.lock(self.host, table, r),
            _ => Ok(()),
        }
    }

    fn release(&mut self) {
        if let (table, _, Some(r)) = Engine::context(self.host) {
            let w = self.host.window().id;
            self.e.locks.release(w, table, r as u32);
        }
    }

    /// Another open record (a related one) is committed first.
    fn open(&mut self) -> Result<u16, RecordError> {
        let (table, _, rec) = Engine::context(self.host);
        let Some(r) = rec else {
            return Ok(error::RECORD_MISSING as u16);
        };
        if !self.e.is_open(table, r) {
            let c = self.commit()?;
            if c != 0 {
                return Ok(c);
            }
            let old = self
                .host
                .db()
                .table(table)
                .and_then(|t| t.records.get(r))
                .cloned();
            if self.may(RecordOp::Edit).is_ok() {
                self.host.db().hold(table, r);
            }
            self.e.open.push((table, r, old));
        }
        Ok(0)
    }

    /// A new record goes last in the found set, a copy right after its
    /// original.
    fn create(&mut self, copy: bool) -> Result<u16, RecordError> {
        let (table, _, rec) = Engine::context(self.host);
        let auto = self.e.auto_enter();
        let db = self.host.db();
        let made = match (copy, rec) {
            (true, Some(src)) => db.duplicate_record(table, src),
            (true, None) => None,
            (false, _) => db.new_record_with(table, auto),
        };
        let Some(r) = made else {
            return Ok(error::RECORD_MISSING as u16);
        };
        let w = self.host.window();
        if copy {
            w.found.insert(w.current + 1, r);
            w.current += 1;
        } else {
            w.found.push(r);
            w.current = w.found.len() - 1;
        }
        self.e.open.push((table, r, None));
        Ok(0)
    }

    fn discard(&mut self) {
        let me = self.host.window().id;
        let open = self.e.opened(me);
        self.e.close_open(me);
        self.host.db().undo_foreign();
        // A new record of another file is gone with it: [`Self::delete`]
        // takes it out of the found set, here when it is not the current one.
        let (table, _, rec) = Engine::context(self.host);
        let new = |o: &crate::Opened| o.2.is_none() && (o.0, Some(o.1)) == (table, rec);
        if !open.iter().any(new) {
            self.drop_missing();
        }
        let mut made: std::collections::BTreeMap<u32, Vec<usize>> = Default::default();
        for o in open {
            let own = new(&o);
            let (table, r, was) = o;
            self.host.db().release(table, r);
            let Some(t) = self.host.db().tables.iter_mut().find(|t| t.id == table) else {
                continue;
            };
            match was {
                Some(was) => {
                    if let Some(x) = t.records.get_mut(r) {
                        *x = was;
                    }
                }
                // The related records created go with it.
                None if !own => made.entry(table).or_default().push(r),
                None => {}
            }
        }
        for (table, del) in made {
            self.e.remove_records(self.host, table, &del, false);
        }
    }

    fn delete(&mut self) -> Result<(), RecordError> {
        self.take_out(true)
    }

    fn drop_new(&mut self) -> Result<(), RecordError> {
        self.take_out(false)
    }
}

impl Recs<'_> {
    /// Removes the current record, with `cascade` the related records its
    /// relationships delete. The step checked the privilege; a revert
    /// needs none.
    fn take_out(&mut self, cascade: bool) -> Result<(), RecordError> {
        let (table, _, Some(r)) = Engine::context(self.host) else {
            return Ok(());
        };
        let db = self.host.db();
        let Some(t) = db.foreign(table).and_then(|d| d.table(table)) else {
            let gone = self.e.remove_records(self.host, table, &[r], cascade);
            if cascade {
                self.e.touched(gone.iter().map(|(t, x)| (*t, x.id)));
            }
            return Ok(());
        };
        if r >= t.records.len() {
            self.drop_missing();
        } else if let Err(code) = self.e.delete_foreign(self.host, table, r) {
            self.host.db().access.denied = Some(code);
        }
        Ok(())
    }
}
