//! What drawing works out from the data and keeps until it changes: on a
//! file of tens of thousands of records, matching a portal, listing a
//! value list or summing a column again on every frame is what makes the
//! window slow. Everything here is dropped as soon as a record or a
//! global is written ([`engine::Database::data_stamp`]).
//!
//! ponytail: values calculated from the clock or from Get functions are
//! not tracked (a portal filter using them is never kept); they follow at
//! the next change.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use engine::{Database, Order, Summaries};
use fmp12::layouts::{Layout, LayoutObject, Part};

use crate::{Doc, Globals};

/// Related records by (from occurrence, record, to occurrence).
type RelatedSets = BTreeMap<(u32, usize, u32), Vec<usize>>;

/// Items of a value list, and what they show when it shows its second
/// field only.
pub(crate) type Items = Rc<(Vec<String>, BTreeMap<String, String>)>;

#[derive(Default)]
pub(crate) struct Memo {
    kept: RefCell<Kept>,
    /// The data's stamp and [`crate::data_fingerprint`].
    print: Cell<Option<(u64, u64)>>,
}

#[derive(Default)]
struct Kept {
    /// The data's stamp, and whether a full-access script's step ran: it
    /// sees more than the account ([`engine::Access::elevated`]).
    stamp: (u64, bool),
    /// Who all this was made for: another account sees other values.
    session: Option<fmp12::security::Session>,
    globals: Globals,
    lists: Lists,
    related: RelatedSets,
    items: BTreeMap<u32, Items>,
    completions: Option<((u32, u32, String), Vec<String>)>,
    /// By portal object, from, record, to.
    portals: HashMap<(u64, u32, usize, u32), Portal>,
    shown: Option<Rc<Shown>>,
}

/// The value lists' definitions and other files' items.
type Lists = (
    Vec<fmp12::valuelists::ValueList>,
    BTreeMap<(u32, u32), Vec<String>>,
);

/// A portal's rows, and what they were made from.
struct Portal {
    object: LayoutObject,
    found: Vec<usize>,
    rows: Vec<usize>,
}

/// List view's flow ([`crate::list_flow`]).
pub(crate) type Flow = Rc<(f64, Vec<usize>, Vec<(usize, usize, f64)>)>;

/// What depends on the found set on screen, and its sort.
#[derive(Default)]
pub(crate) struct Shown {
    table: u32,
    found: Vec<usize>,
    sort: Vec<(u32, Order)>,
    pub(crate) sums: Summaries,
    /// Table view's totals, by field.
    pub(crate) totals: RefCell<BTreeMap<u32, String>>,
    flow: RefCell<Option<(u64, Vec<Part>, Flow)>>,
    pages: RefCell<Option<(Drawn, Rc<Vec<print::Page>>)>>,
}

/// What pages are laid out from: the layout, its theme, the paper.
type Drawn = (Layout, Option<fmp12::theme::Theme>, print::Paper);

impl Kept {
    /// What the `$$` variables change goes when they did.
    fn see_globals(&mut self, db: &Database) {
        if self.globals != db.windows.globals {
            self.globals = db.windows.globals.clone();
            self.portals.clear();
            self.shown = None;
        }
    }
}

impl Memo {
    /// [`crate::data_fingerprint`], hashed only when a record or a global
    /// was written since the last time.
    pub(crate) fn fingerprint(&self, db: &Database) -> u64 {
        let stamp = db.data_stamp();
        if let Some((s, print)) = self.print.get()
            && s == stamp
        {
            return print;
        }
        let print = crate::data_fingerprint(db);
        self.print.set(Some((stamp, print)));
        print
    }

    /// `f` on what is kept for the data as it is now.
    fn now<R>(&self, db: &Database, f: impl FnOnce(&mut Kept) -> R) -> R {
        let mut k = self.kept.borrow_mut();
        let stamp = (db.data_stamp(), db.access.elevated);
        if k.stamp != stamp {
            *k = Kept {
                stamp,
                session: std::mem::take(&mut k.session),
                globals: std::mem::take(&mut k.globals),
                lists: std::mem::take(&mut k.lists),
                ..Default::default()
            };
        }
        f(&mut k)
    }

    /// Before each frame: what a `$$` variable, a value list's
    /// definition or another login changes goes too.
    pub(crate) fn refresh(&self, db: &Database) {
        self.now(db, |k| {
            if k.session != db.access.session {
                *k = Kept {
                    stamp: k.stamp,
                    session: db.access.session.clone(),
                    ..Default::default()
                };
            }
            k.see_globals(db);
            if k.lists.0 != db.value_lists || k.lists.1 != db.external_lists {
                k.lists = (db.value_lists.clone(), db.external_lists.clone());
                k.items.clear();
            }
        });
    }
}

impl Doc {
    /// [`Database::related`] for drawing.
    pub(crate) fn related(&self, from: u32, record: usize, to: u32) -> Vec<usize> {
        let (memo, key) = (&self.related_cache, (from, record, to));
        if let Some(v) = memo.now(&self.db, |k| k.related.get(&key).cloned()) {
            return v;
        }
        let v = self.db.related(from, record, to);
        memo.now(&self.db, |k| k.related.insert(key, v.clone()));
        v
    }

    /// Value list `id`'s values and labels, for drawing.
    pub(crate) fn list_items(&self, id: u32) -> Items {
        let memo = &self.related_cache;
        if let Some(v) = memo.now(&self.db, |k| k.items.get(&id).cloned()) {
            return v;
        }
        let v = Rc::new((
            self.db.value_list_values(id),
            self.db.value_list_labels(id).unwrap_or_default(),
        ));
        memo.now(&self.db, |k| k.items.insert(id, v.clone()));
        v
    }

    /// [`Database::completions`] for drawing.
    pub(crate) fn completions(&self, table: u32, field: u32, prefix: &str) -> Vec<String> {
        let (memo, key) = (&self.related_cache, (table, field, prefix.to_string()));
        let known = memo.now(&self.db, |k| {
            let c = k.completions.as_ref().filter(|c| c.0 == key);
            c.map(|c| c.1.clone())
        });
        known.unwrap_or_else(|| {
            let v = self.db.completions(table, field, prefix);
            memo.now(&self.db, |k| k.completions = Some((key, v.clone())));
            v
        })
    }

    /// A portal's rows: `make`'s, unless they are known for `o` and the
    /// found set `found` (of a portal on the layout's own occurrence).
    pub(crate) fn portal(
        &self,
        o: &LayoutObject,
        (from, record, to): (u32, usize, u32),
        found: &[usize],
        make: impl FnOnce() -> Vec<usize>,
    ) -> Vec<usize> {
        let (memo, key) = (&self.related_cache, (o.id, from, record, to));
        let known = memo.now(&self.db, |k| {
            // A script may ask between two frames, its `$$` just set.
            k.see_globals(&self.db);
            let p = k.portals.get(&key);
            p.filter(|p| p.object == *o && p.found == found)
                .map(|p| p.rows.clone())
        });
        known.unwrap_or_else(|| {
            let rows = make();
            let p = Portal {
                object: o.clone(),
                found: found.to_vec(),
                rows: rows.clone(),
            };
            memo.now(&self.db, |k| k.portals.insert(key, p));
            rows
        })
    }

    /// What is kept for the found set `found` of `table` in its sort.
    pub(crate) fn shown(&self, table: u32, found: &[usize], sort: &[(u32, Order)]) -> Rc<Shown> {
        self.related_cache.now(&self.db, |k| {
            if let Some(s) = &k.shown
                && (s.table, s.found.as_slice(), s.sort.as_slice()) == (table, found, sort)
            {
                return s.clone();
            }
            let s = Rc::new(Shown {
                table,
                found: found.to_vec(),
                sort: sort.to_vec(),
                ..Default::default()
            });
            k.shown = Some(s.clone());
            s
        })
    }
}

impl Shown {
    /// [`crate::list_flow`] of this found set, `sort` its fields.
    pub(crate) fn flow(&self, db: &Database, layout: &Layout, sort: &[u32]) -> Flow {
        if let Some((to, parts, f)) = &*self.flow.borrow()
            && (*to, parts) == (layout.table_occurrence, &layout.parts)
        {
            return f.clone();
        }
        let f = Rc::new(crate::list_flow(db, layout, &self.found, sort));
        let kept = (layout.table_occurrence, layout.parts.clone(), f.clone());
        *self.flow.borrow_mut() = Some(kept);
        f
    }

    /// [`print::paginate`] of this found set.
    pub(crate) fn pages(
        &self,
        db: &Database,
        layout: &Layout,
        paper: &print::Paper,
    ) -> Rc<Vec<print::Page>> {
        let theme = db.themes.iter().find(|t| t.number == layout.theme);
        if let Some(((l, t, p), pages)) = &*self.pages.borrow()
            && (l, t.as_ref(), p) == (layout, theme, paper)
        {
            return pages.clone();
        }
        let pages = Rc::new(print::paginate(db, layout, &self.found, &self.sort, paper));
        *self.pages.borrow_mut() = Some(((layout.clone(), theme.cloned(), *paper), pages.clone()));
        pages
    }
}
