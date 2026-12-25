//! Occurrences of another file's tables (SCH-04 §2.5).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use engine::replace::{FindReplace, ReplaceWith, replace_all, replace_field_contents};
use engine::{Action, Database, Request};
use fmp12::graph::external_id;
use fmp12::schema::DataType;
use fmp12::schema_edit::{Editor, FieldSpec, RelationshipSpec};
use fmp12::security::{self, Security};

/// A file named `name`: one table, `fields`, and `rows` of their values.
fn file(name: &str, fields: &[(&str, DataType)], rows: &[&[&str]]) -> fmp12::File {
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file(name).unwrap()).unwrap();
    let t = fmp12::schema::tables(&f).unwrap()[0].id;
    let mut ed = Editor::open(&f).unwrap();
    let ids: Vec<u32> = fields
        .iter()
        .map(|(n, d)| ed.add_field(t, &FieldSpec::new(n, *d)).unwrap())
        .collect();
    let f = f.replaced(ed.finish().unwrap()).unwrap();
    let mut db = Database::load(&f).unwrap();
    for row in rows {
        let r = db.new_record(t).unwrap();
        let v = ids.iter().zip(*row).map(|(i, s)| (*i, s.to_string()));
        db.set_values(t, r, &v.collect::<Vec<_>>());
    }
    f.replaced(db.save(&f).unwrap()).unwrap()
}

/// Orders (another file): customer, amount, secret.
fn orders() -> fmp12::File {
    let rows: &[&[&str]] = &[
        &["1", "30", "s1"],
        &["2", "5", "s2"],
        &["1", "10", "s3"],
        &["1", "20", "s4"],
    ];
    let n = DataType::Number;
    file(
        "orders",
        &[("Cust", n), ("Amount", n), ("Secret", DataType::Text)],
        rows,
    )
}

/// Customers, with an occurrence « Orders » of the other file's table,
/// related by customer with record creation and cascade delete on.
struct Two {
    f: fmp12::File,
    db: Database,
    here: u32,
    to: u32,
    own: u32,
    ext: u32,
    other: u32,
}

fn two(other: &fmp12::File, open: Result<Database, u32>) -> Two {
    let rows: &[&[&str]] = &[&["1", "Ann"], &["2", "Bob"]];
    let f = file(
        "customers",
        &[("Id", DataType::Number), ("Name", DataType::Text)],
        rows,
    );
    let mut b = f.bytes().to_vec();
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let lines = [fmstore::occurrences::SourcePath::parse("file:orders")];
    let src = fmstore::occurrences::add_source(&mut b, "orders", &lines, who, Default::default())
        .unwrap();
    let mut f = f.replaced(b).unwrap();
    let native = fmp12::schema::tables(other).unwrap()[0].id;
    let mut db = Database::load(&f).unwrap();
    let own = db.tables[0].id;
    // The two tables have the same id in their files.
    assert_eq!(own, native);
    let here = db.occurrences[0].id;
    let ext = external_id(src, native);
    let to = db.add_occurrence(&mut f, ext, "Orders").unwrap();
    let locale = db.locale.clone();
    let opened = open.map(|d| Arc::new(d.into_external(src, &locale)));
    db.attach_external(&mut f, [(src, opened)].into()).unwrap();
    Two {
        f,
        db,
        here,
        to,
        own,
        ext,
        other: src,
    }
}

fn related(other: &fmp12::File) -> Two {
    let mut x = two(other, Ok(Database::load(other).unwrap()));
    let (id, cust) = (field(&x, x.own, "Id"), field(&x, x.ext, "Cust"));
    let mut spec = RelationshipSpec::equal(x.here, id, x.to, cust);
    spec.right_options.create = true;
    spec.right_options.delete = true;
    x.db.edit_schema(&mut x.f, |ed| ed.add_relationship(&spec))
        .unwrap();
    x
}

fn field(x: &Two, table: u32, name: &str) -> u32 {
    x.db.table(table).unwrap().field_by_name(name).unwrap().id
}

fn eval(x: &Two, src: &str) -> String {
    x.db.eval_source(src, x.own, x.here, Some(0)).to_text()
}

#[test]
fn records_show_in_calculations_finds_and_sorts() {
    let mut x = related(&orders());
    assert_eq!(x.db.table_of(x.to).unwrap().records.len(), 4);
    assert_eq!(x.db.related(x.here, 0, x.to), [0, 2, 3]);
    assert_eq!(eval(&x, "Orders::Amount"), "30");
    assert_eq!(eval(&x, "Count ( Orders::Amount )"), "3");
    assert_eq!(eval(&x, "Sum ( Orders::Amount )"), "60");
    assert_eq!(eval(&x, "List ( Orders::Amount )"), "30\r10\r20");
    assert_eq!(
        eval(
            &x,
            "ExecuteSQL ( \"SELECT SUM(Amount) FROM Orders\" ; \"\" ; \"\" )"
        ),
        "65"
    );
    let amount = field(&x, x.ext, "Amount");
    let req = |k: u32, v: &str| Request {
        criteria: [(k, v.to_string())].into(),
        omit: false,
    };
    assert_eq!(
        engine::find_from(&x.db, x.to, &[req(amount, ">9")]).unwrap(),
        [0, 2, 3]
    );
    let key = engine::related_key(x.to, amount);
    assert_eq!(
        engine::find_from(&x.db, x.here, &[req(key, "5")]).unwrap(),
        [1]
    );
    let mut all = vec![0, 1, 2, 3];
    engine::sort(
        &x.db,
        x.ext,
        &mut all,
        &[(amount, engine::Order::Ascending)],
    );
    assert_eq!(all, [1, 2, 3, 0]);

    // A calculation naming the other file's fields keeps its formula when
    // the file is read again, before and after the other file is opened.
    let spec = FieldSpec::calculated("Total", DataType::Number, "Sum ( Orders::Amount )");
    let own = x.own;
    let total = x.db.add_field(&mut x.f, own, &spec).unwrap();
    assert_eq!(x.db.value(own, 0, total).to_text(), "60");
    let saved = x.f.replaced(x.db.save(&x.f).unwrap()).unwrap();
    let mut again = fmp12::File::from_bytes(saved.bytes().to_vec()).unwrap();
    let mut db = Database::load(&again).unwrap();
    assert!(db.table_of(x.to).is_none());
    db.attach_external(&mut again, x.db.external.clone())
        .unwrap();
    assert_eq!(db.value(own, 0, total).to_text(), "60");
    assert_eq!(db.save(&again).unwrap(), saved.bytes());
}

/// Opened to be read only, every write is refused: the other database keeps its records, this
/// file gains none of them, and the saved bytes hold none.
#[test]
fn nothing_writes_the_other_file() {
    let mut x = related(&orders());
    let (ext, to) = (x.ext, x.to);
    let amount = field(&x, ext, "Amount");
    let other = x.db.external[&x.other].clone().unwrap();
    let before = format!("{:?}", other.tables);
    let own = format!("{:?}", x.db.tables);
    let bytes = x.db.save(&x.f).unwrap();
    let db = &mut x.db;

    assert!(!db.can_edit_field(ext, 0, amount));
    assert!(db.can_see(ext, 0, amount));
    db.set_values(ext, 0, &[(amount, "99".into())]);
    assert_eq!(db.last_denied(), Some(engine::FIELD_DENIED));
    assert_eq!(db.new_record(ext), None);
    assert_eq!(db.last_denied(), Some(engine::RECORD_DENIED));
    assert_eq!(db.duplicate_record(ext, 0), None);
    assert!(db.delete_record(ext, 0).is_empty());
    db.last_denied();
    assert!(db.creates_related(x.here, to).is_none());
    assert_eq!(db.new_related_record(x.here, 1, to, true), None);
    db.insert_file(ext, 0, amount, 1, "a.txt", vec![1]);
    db.relookup(ext, &[0, 1], amount);
    db.commit_record(ext, 0);
    db.assign_serials(ext, 0, engine::When::Commit);
    let with = ReplaceWith::Value("7".into());
    for auto in [true, false] {
        assert!(replace_field_contents(db, ext, &[0, 1], amount, &with, auto).is_err());
    }
    let fr = FindReplace {
        find: "3".into(),
        replace: "4".into(),
        ..Default::default()
    };
    assert_eq!(replace_all(db, ext, &[0, 1, 2, 3], &[amount], &fr), 0);
    let opts = engine::import::Options {
        mapping: engine::import::Mapping::ByOrder(vec!["Amount".into()]),
        ..Default::default()
    };
    assert!(engine::import::import(db, ext, &[], vec![vec!["8".into()]], &opts).is_err());
    db.last_denied();

    let now = db.external[&x.other].clone().unwrap();
    assert_eq!(format!("{:?}", now.tables), before);
    assert_eq!(format!("{:?}", db.tables), own);
    assert_eq!(db.save(&x.f).unwrap(), bytes);
    // A cascade delete stops at the other file's records.
    let gone = db.delete_record(x.own, 0);
    assert_eq!(gone.len(), 1);
    assert_eq!(db.table(ext).unwrap().records.len(), 4);
}

/// The other file's accounts decide what is seen: a table, a record or a
/// field its account may not view gives no value, stored or calculated.
#[test]
fn the_other_files_privileges_hold() {
    let o = orders();
    let t = fmp12::schema::tables(&o).unwrap()[0].id;
    let secret = Database::load(&o).unwrap().tables[0]
        .field_by_name("Secret")
        .unwrap()
        .id;
    let s = Security::load(&o).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut set = new.sets[1].clone();
    set.name = "Clerks".into();
    let mut ta = security::TableAccess {
        access: security::RecordAccess::ALL,
        ..Default::default()
    };
    ta.fields.insert(secret, security::NO_ACCESS);
    set.tables.insert(t, ta);
    let id = new.add_set(set.clone());
    new.add_account(security::Account::new("clerk", "test123", id));
    set.name = "Blind".into();
    set.tables.get_mut(&t).unwrap().access.view = security::Level::No;
    let id = new.add_set(set);
    new.add_account(security::Account::new("blind", "test123", id));
    let a = new.accounts.iter_mut().find(|a| a.name == "Admin").unwrap();
    a.set_password("test123");
    let o = o
        .replaced(security::save(&o, &admin, &new).unwrap())
        .unwrap();
    assert!(Database::load(&o).is_err());

    let x = two(&o, Ok(Database::load_as(&o, "clerk", "test123").unwrap()));
    let amount = field(&x, x.ext, "Amount");
    assert_eq!(x.db.value(x.ext, 0, amount).to_text(), "30");
    assert!(!x.db.can_see(x.ext, 0, secret));
    assert!(!x.db.can_edit_field(x.ext, 0, amount));
    assert_eq!(x.db.value(x.ext, 0, secret).to_text(), "");
    assert!(!format!("{:?}", x.db.external).contains("\"s1\""));

    let x = two(&o, Ok(Database::load_as(&o, "blind", "test123").unwrap()));
    assert!(!x.db.can(Action::View, x.ext, Some(0)));
    assert_eq!(x.db.value(x.ext, 0, amount).to_text(), "");

    // Login refused: no table, no record, and the error for scripts.
    let x = two(&o, Err(212));
    assert!(x.db.table_of(x.to).is_none());
    assert_eq!(x.db.external_error(x.to), Some(212));
    assert_eq!(x.db.external_error(x.here), None);
}

/// Dates, times and numbers come in the current file's formats.
#[test]
fn formats_of_the_other_file_are_converted() {
    let rows: &[&[&str]] = &[&["12/31/2026", "1.5"]];
    let o = file("o", &[("D", DataType::Date), ("N", DataType::Number)], rows);
    let mut db = Database::load(&o).unwrap();
    let us = fmp12::schema::Locale::default();
    db.locale = us.clone();
    let (t, d, n) = (
        db.tables[0].id,
        db.tables[0].fields[0].id,
        db.tables[0].fields[1].id,
    );
    let r = &mut db.tables[0].records[0].values;
    r.insert(d, "12/31/2026".into());
    r.insert(n, "1.5".into());
    let fr = fmp12::schema::Locale {
        date_order: fmp12::schema::DateOrder::Dmy,
        decimal: ',',
        language: 24,
        ..us
    };
    let want = db.value(t, 0, d);
    let e = db.into_external(3, &fr);
    let t = external_id(3, t);
    assert_eq!(e.value(t, 0, d), want);
    assert_eq!(e.value(t, 0, n).to_text(), "1.5");
    assert_eq!(e.tables[0].records[0].values[&d], "31/12/2026");
    assert_eq!(e.tables[0].records[0].values[&n], "1,5");
}

/// [`related`], the other file open to changes.
fn writable(other: &fmp12::File, db: Database) -> Two {
    let mut x = related(other);
    let locale = x.db.locale.clone();
    let view = Arc::new(db.into_writable_external(x.other, &locale));
    x.db.attach_external(&mut x.f, [(x.other, Ok(view))].into())
        .unwrap();
    x
}

/// Saves the pending changes as the other file's next state.
fn save(x: &mut Two, o: &fmp12::File) -> fmp12::File {
    let mut out = None;
    x.db.save_foreign(|s, db| {
        assert_eq!(s, x.other);
        out = Some(o.replaced(db.save(o)?)?);
        Ok::<_, fmp12::Error>(())
    })
    .unwrap();
    out.expect("nothing was pending")
}

fn column(db: &Database, field: &str) -> Vec<String> {
    let t = &db.tables[0];
    let f = t.field_by_name(field).unwrap().id;
    let v = |r: &engine::Record| r.values.get(&f).cloned().unwrap_or_default();
    t.records.iter().map(v).collect()
}

/// Several records of the other file go in one call, each once, whatever
/// moves meanwhile; the relationship's index and the data's stamp follow
/// that file's changes.
#[test]
fn many_deletions_and_the_index_follow_the_other_file() {
    let o = orders();
    let mut x = writable(&o, Database::load(&o).unwrap());
    let (ext, cust) = (x.ext, field(&x, x.ext, "Cust"));
    let rows = |x: &Two| {
        x.db.related(x.here, 0, x.to);
        x.db.related(x.here, 0, x.to)
    };
    assert_eq!(rows(&x), [0, 2, 3]);
    let before = x.db.data_stamp();
    x.db.set_values(ext, 1, &[(cust, "1".into())]);
    assert_ne!(x.db.data_stamp(), before);
    assert_eq!(rows(&x), [0, 1, 2, 3]);
    x.db.revert_foreign();
    assert_eq!(rows(&x), [0, 2, 3]);
    let ids = |x: &Two| -> Vec<u32> {
        let t = x.db.table(ext).unwrap();
        t.records.iter().map(|r| r.id).collect()
    };
    let was = ids(&x);
    let gone = x.db.delete_records(ext, &[2, 0, 2, 9]);
    assert_eq!(gone, [(ext, was[2]), (ext, was[0])]);
    assert_eq!(ids(&x), [was[1], was[3]]);
    assert_eq!(rows(&x), [1]);
    x.db.revert_foreign();
    assert_eq!(ids(&x), was);
    // Nor any where that file is only read.
    let mut x = related(&o);
    assert!(x.db.delete_records(ext, &[0, 1]).is_empty());
    assert_eq!(x.db.last_denied(), Some(engine::RECORD_DENIED));
    assert_eq!(ids(&x), was);
}

/// Changes go to the other file alone, once committed; a revert drops
/// them; this file's bytes never change.
#[test]
fn changes_go_to_the_other_file() {
    let o = orders();
    let mut x = writable(&o, Database::load(&o).unwrap());
    let own = x.db.save(&x.f).unwrap();
    let (ext, amount, cust) = (x.ext, field(&x, x.ext, "Amount"), field(&x, x.ext, "Cust"));

    x.db.set_values(ext, 0, &[(amount, "99".into())]);
    assert_eq!(eval(&x, "Sum ( Orders::Amount )"), "129");
    // Typed in place, not yet handed over.
    *x.db.table_mut(ext, 1).unwrap().raw_mut(1, amount).unwrap() = "6".into();
    assert!(x.db.foreign_pending());
    x.db.revert_foreign();
    assert!(!x.db.foreign_pending());
    assert_eq!(eval(&x, "Sum ( Orders::Amount )"), "60");

    *x.db.table_mut(ext, 1).unwrap().raw_mut(1, amount).unwrap() = "6".into();
    let r = x.db.new_related_record(x.here, 1, x.to, true).unwrap();
    x.db.set_values(ext, r, &[(amount, "7".into())]);
    assert_eq!(x.db.delete_record(ext, 0).len(), 1);
    let o2 = save(&mut x, &o);
    assert!(!x.db.foreign_pending());
    let db = Database::load(&fmp12::File::from_bytes(o2.bytes().to_vec()).unwrap()).unwrap();
    assert_eq!(column(&db, "Amount"), ["6", "10", "20", "7"]);
    assert_eq!(column(&db, "Cust"), ["2", "1", "1", "2"]);
    assert_eq!(column(&db, "Secret"), ["s2", "s3", "s4", ""]);
    // The edited record counts a modification, the others none.
    let was = Database::load(&o).unwrap();
    assert_eq!(
        db.tables[0].records[0].modifications,
        was.tables[0].records[1].modifications + 1
    );
    assert_eq!(
        db.tables[0].records[1].modifications,
        was.tables[0].records[2].modifications
    );
    assert_eq!(x.db.save(&x.f).unwrap(), own);
    assert_eq!(eval(&x, "Sum ( Orders::Amount )"), "30");

    // A save that fails keeps the change pending, then revert drops it.
    x.db.set_values(ext, 0, &[(cust, "8".into())]);
    assert_eq!(x.db.save_foreign(|_, _| Err(300)), Err(300));
    assert!(x.db.foreign_pending());
    x.db.revert_foreign();
    assert_eq!(x.db.value(ext, 0, cust).to_text(), "2");
}

/// The other file's account decides, table by table, record by record and
/// field by field, for what is typed too.
#[test]
fn the_other_files_privileges_refuse_changes() {
    let o = orders();
    let t = fmp12::schema::tables(&o).unwrap()[0].id;
    let id = |n: &str| {
        let db = Database::load(&o).unwrap();
        db.tables[0].field_by_name(n).unwrap().id
    };
    let (secret, amount) = (id("Secret"), id("Amount"));
    let s = Security::load(&o).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut set = new.sets[1].clone();
    let mut access = security::RecordAccess::ALL;
    access.create = security::Level::No;
    access.delete = security::Level::No;
    let mut ta = security::TableAccess {
        access,
        ..Default::default()
    };
    ta.fields.insert(secret, security::VIEW_ONLY);
    set.name = "Clerks".into();
    set.tables.insert(t, ta);
    let sid = new.add_set(set);
    new.add_account(security::Account::new("clerk", "test123", sid));
    let a = new.accounts.iter_mut().find(|a| a.name == "Admin").unwrap();
    a.set_password("test123");
    let o = o
        .replaced(security::save(&o, &admin, &new).unwrap())
        .unwrap();
    let mut x = two(&o, Err(212));
    let clerk = Database::load_as(&o, "clerk", "test123").unwrap();
    let locale = x.db.locale.clone();
    let view = Arc::new(clerk.into_writable_external(x.other, &locale));
    x.db.attach_external(&mut x.f, [(x.other, Ok(view))].into())
        .unwrap();
    let db = &mut x.db;
    assert!(db.can_edit_field(x.ext, 0, amount));
    assert!(!db.can_edit_field(x.ext, 0, secret));
    db.set_values(x.ext, 0, &[(secret, "no".into())]);
    assert_eq!(db.last_denied(), Some(engine::FIELD_DENIED));
    // Set Field with styled text: refused, its styles are too, whether the
    // text is the value's own or not.
    for text in ["s1", "no"] {
        db.set_values(x.ext, 0, &[(secret, text.into())]);
        let formula = format!("TextStyleAdd ( \"{text}\" ; Bold )");
        let v = calc::evaluate(&formula, &mut calc::MemoryContext::default()).unwrap();
        db.store_styles(x.ext, 0, secret, &v);
        assert!(!db.foreign_pending(), "{text}");
        assert_eq!(db.last_denied(), Some(engine::FIELD_DENIED));
        db.store_styles(x.ext, 0, secret, &v);
        assert!(!db.foreign_pending(), "{text}");
    }
    assert_eq!(db.new_record(x.ext), None);
    assert_eq!(db.last_denied(), Some(engine::RECORD_DENIED));
    assert!(db.delete_record(x.ext, 0).is_empty());
    assert_eq!(db.last_denied(), Some(engine::RECORD_DENIED));
    assert!(!db.foreign_pending());
    *db.table_mut(x.ext, 0).unwrap().raw_mut(0, secret).unwrap() = "typed".into();
    assert!(db.validate_foreign(true).is_empty());
    assert_eq!(db.last_denied(), Some(engine::FIELD_DENIED));
    let mut n = 0;
    db.save_foreign(|_, _| {
        n += 1;
        Ok::<_, u32>(())
    })
    .unwrap();
    assert_eq!(n, 0, "a refused edit was saved");
    db.revert_foreign();
    db.set_values(x.ext, 0, &[(amount, "1".into())]);
    assert_eq!(db.last_denied(), None);
    assert!(db.foreign_pending());
}

/// A record the other file's account may delete but not view is refused
/// here, and stays: a deletion refused leaves nothing pending.
#[test]
fn a_hidden_record_of_the_other_file_is_not_deleted() {
    let o = orders();
    let t = fmp12::schema::tables(&o).unwrap()[0].id;
    let s = Security::load(&o).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut set = new.sets[1].clone();
    let mut access = security::RecordAccess::ALL;
    access.view = security::Level::No;
    let ta = security::TableAccess {
        access,
        ..Default::default()
    };
    set.name = "Blind".into();
    set.tables.insert(t, ta);
    let sid = new.add_set(set);
    new.add_account(security::Account::new("blind", "test123", sid));
    let a = new.accounts.iter_mut().find(|a| a.name == "Admin").unwrap();
    a.set_password("test123");
    let o = o
        .replaced(security::save(&o, &admin, &new).unwrap())
        .unwrap();
    let blind = Database::load_as(&o, "blind", "test123").unwrap();
    // That file alone would let it go.
    assert!(blind.can(Action::Delete, t, Some(0)));
    let mut x = two(&o, Err(212));
    let locale = x.db.locale.clone();
    let view = Arc::new(blind.into_writable_external(x.other, &locale));
    x.db.attach_external(&mut x.f, [(x.other, Ok(view))].into())
        .unwrap();
    let db = &mut x.db;
    assert!(db.delete_record(x.ext, 0).is_empty());
    assert_eq!(db.last_denied(), Some(engine::RECORD_DENIED));
    assert!(!db.foreign_pending());
    assert!(db.delete_records(x.ext, &[0, 1]).is_empty());
    assert!(!db.foreign_pending());
    assert_eq!(db.table(x.ext).unwrap().records.len(), 4);
}

/// The other file's auto-enter, calculations and validation apply, its
/// values in its own formats.
#[test]
fn the_other_files_field_options_apply() {
    let n = DataType::Number;
    let o = file("o", &[("N", n), ("Qty", n)], &[&["1", "2"]]);
    let mut o = o;
    let mut db = Database::load(&o).unwrap();
    let t = db.tables[0].id;
    db.add_field(&mut o, t, &FieldSpec::calculated("Twice", n, "Qty * 2"))
        .unwrap();
    let mut serial = FieldSpec::new("Serial", n);
    serial.auto_enter.serial = Some("10".into());
    serial.validation.not_empty = true;
    let serial = db.add_field(&mut o, t, &serial).unwrap();
    db.locale.decimal = ',';
    let twice = db.tables[0].field_by_name("Twice").unwrap().id;
    let qty = db.tables[0].field_by_name("Qty").unwrap().id;

    let mut x = two(&o, Err(212));
    x.db.locale.decimal = '.';
    let locale = x.db.locale.clone();
    let view = Arc::new(db.into_writable_external(x.other, &locale));
    x.db.attach_external(&mut x.f, [(x.other, Ok(view))].into())
        .unwrap();
    let ext = external_id(x.other, t);
    let r = x.db.new_record(ext).unwrap();
    assert_eq!(x.db.value(ext, r, serial).to_text(), "10");
    x.db.set_values(ext, r, &[(qty, "1.5".into())]);
    assert_eq!(x.db.value(ext, r, twice).to_text(), "3");
    assert_eq!(x.db.table(ext).unwrap().records[r].values[&qty], "1.5");
    x.db.set_values(ext, r, &[(serial, String::new())]);
    let errs = x.db.validate_foreign(true);
    assert_eq!(errs.len(), 1);
    assert_eq!((errs[0].0, errs[0].1, errs[0].2.field), (ext, r, serial));
    let mut own = String::new();
    x.db.save_foreign(|_, db| {
        own = db.tables[0].records[r].values[&qty].clone();
        Ok::<_, u32>(())
    })
    .unwrap();
    assert_eq!(own, "1,5");
}
