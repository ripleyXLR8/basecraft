//! Occurrences of another file's tables (SCH-04 §2.5), read-only.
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

/// Every write is refused: the other database keeps its records, this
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
    assert_eq!(db.new_related_record(x.here, 1, to), None);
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
