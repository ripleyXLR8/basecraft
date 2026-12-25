//! Another file's tables through the screens (`external_ui.rs`): the
//! source, Specify Table, a relationship and a portal made as a user
//! does, then every way the other file can stay closed. Fixtures are
//! made here; the test accounts' password is test123.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use fmp12::schema::DataType;
use fmp12::schema_edit::{Editor, FieldSpec, RelationshipSpec};
use fmp12::scripts::{Script, Step, StepParams, id};
use fmp12::security::{Account, Security};

use super::*;
use crate::journey_tests::{J, press};

/// orders.fmp12's bytes: Cust, Amount; `account` replaces its automatic
/// login with accounts Admin and that one (password test123).
fn orders(account: Option<(&str, bool)>) -> Vec<u8> {
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("orders").unwrap()).unwrap();
    let t = fmp12::schema::tables(&f).unwrap()[0].id;
    let mut ed = Editor::open(&f).unwrap();
    let mut add = |n| {
        ed.add_field(t, &FieldSpec::new(n, DataType::Number))
            .unwrap()
    };
    let (cust, amount) = (add("Cust"), add("Amount"));
    let f = f.replaced(ed.finish().unwrap()).unwrap();
    let mut db = Database::load(&f).unwrap();
    for (c, a) in [("1", "301"), ("2", "502"), ("1", "103")] {
        let r = db.new_record(t).unwrap();
        db.set_values(t, r, &[(cust, c.into()), (amount, a.into())]);
    }
    let f = f.replaced(db.save(&f).unwrap()).unwrap();
    let Some((name, must_change)) = account else {
        return f.bytes().to_vec();
    };
    protect(&f, name, must_change)
}

fn protect(f: &fmp12::File, name: &str, must_change: bool) -> Vec<u8> {
    let s = Security::load(f).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut a = Account::new(name, "test123", 1);
    a.must_change = must_change;
    new.add_account(a);
    let a = new.accounts.iter_mut().find(|a| a.name == "Admin").unwrap();
    a.set_password("test123");
    new.auto_login = None;
    fmp12::security::save(f, &admin, &new).unwrap()
}

/// main.fmp12's bytes: Id (one record, 1; a new one too) and Total (Sum of
/// the other file's amounts), occurrence « Orders » of table 1 of source
/// « orders » at `path`, related by Id, creation allowed; its layout shows
/// Orders.
fn main_file(path: &str) -> Vec<u8> {
    main_with(&[("Orders", path)])
}

/// [`main_file`] with an occurrence and its source for each of `others`.
fn main_with(others: &[(&str, &str)]) -> Vec<u8> {
    let f = fmp12::File::from_bytes(crate::launch::blank_file("main").unwrap()).unwrap();
    let mut b = f.bytes().to_vec();
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let sources: Vec<u32> = others
        .iter()
        .map(|(name, path)| {
            let (name, lines) = (
                name.to_lowercase(),
                [fmstore::occurrences::SourcePath::parse(path)],
            );
            fmstore::occurrences::add_source(&mut b, &name, &lines, who, Default::default())
                .unwrap()
        })
        .collect();
    let mut f = f.replaced(b).unwrap();
    let mut db = Database::load(&f).unwrap();
    let (t, here) = (db.tables[0].id, db.occurrences[0].id);
    let mut id = FieldSpec::new("Id", DataType::Number);
    id.auto_enter.calculation = Some("1".into());
    let id = db.add_field(&mut f, t, &id).unwrap();
    let r = db.new_record(t).unwrap();
    db.set_values(t, r, &[(id, "1".into())]);
    // The other files' tables as this one will see them.
    let o = fmp12::File::from_bytes(orders(None)).unwrap();
    let locale = db.locale.clone();
    let mut open = engine::ExternalFiles::new();
    for (src, (name, _)) in sources.into_iter().zip(others) {
        let other = Database::load(&o).unwrap();
        let ext = fmp12::graph::external_id(src, other.tables[0].id);
        let cust = other.tables[0].field_by_name("Cust").unwrap().id;
        let to = db.add_occurrence(&mut f, ext, name).unwrap();
        open.insert(src, Ok(other.into_external(src, &locale).into()));
        db.attach_external(&mut f, open.clone()).unwrap();
        let mut rel = RelationshipSpec::equal(here, id, to, cust);
        rel.right_options.create = true;
        db.add_relationship(&mut f, &rel).unwrap();
    }
    let total = FieldSpec::calculated("Total", DataType::Number, "Sum ( Orders::Amount )");
    db.add_field(&mut f, t, &total).unwrap();
    db.save(&f).unwrap()
}

fn painted(j: &J) -> Vec<String> {
    let shapes = &j.h.output().shapes;
    let text = |s: &egui::epaint::ClippedShape| match &s.shape {
        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
        _ => None,
    };
    shapes.iter().filter_map(text).collect()
}

fn shows(j: &J, text: &str) -> bool {
    painted(j).iter().any(|s| s == text)
}

/// Opens `path` in this window, again if it is open.
fn open(j: &mut J, path: &Path) {
    j.h.state_mut().load_path(path);
    j.run(6);
}

/// `text` typed in the login dialog's password box, then *Log In*.
fn log_in(j: &mut J, text: &str) {
    j.h.get_by_label("Password:").focus();
    j.run(1);
    j.h.get_by_label("Password:").type_text(text);
    j.run(1);
    assert!(j.click("Log In"));
}

fn orders_to(j: &J) -> u32 {
    let o = &j.db().occurrences;
    o.iter().find(|o| o.source() != 0).unwrap().id
}

/// Main::Total: the sum of the other file's amounts for customer 1.
fn total(j: &J) -> String {
    let db = j.db();
    let to = db.occurrences[0].id;
    db.eval_source("Sum ( Orders::Amount )", db.tables[0].id, to, Some(0))
        .to_text()
}

/// Files main and orders in a fresh folder; `(j, main, orders)`.
fn start(name: &str, other: Option<Vec<u8>>) -> (J, std::path::PathBuf, std::path::PathBuf) {
    let mut j = J::new();
    let dir = J::dir(name);
    j.tmp.push(dir.clone());
    let (main, orders) = (dir.join("main.fmp12"), dir.join("orders.fmp12"));
    std::fs::write(&main, main_file("file:orders")).unwrap();
    if let Some(b) = other {
        std::fs::write(&orders, b).unwrap();
    }
    (j, main, orders)
}

/// The issue's journey: External Data Sources, Specify Table, a
/// relationship, a portal; the other file's records show, one is edited,
/// one is made in the empty row, and only the other file gains them.
#[test]
fn journey_portal_on_another_files_table() {
    let mut j = J::new();
    let dir = J::dir("ext");
    j.tmp.push(dir.clone());
    let (path, other) = (dir.join("Main.fmp12"), dir.join("orders.fmp12"));
    let before = orders(None);
    std::fs::write(&other, &before).unwrap();
    j.blank(&path);
    assert!(j.menu(&["File", "Manage", "External Data Sources…"]));
    assert!(j.click("New..."), "New...");
    assert!(j.type_into("Name:", "Shop"));
    assert!(j.type_into("File Path", "file:orders"));
    assert!(j.click("OK"), "the source editor's OK");
    assert!(j.click("OK"), "External Data Sources' OK");

    assert!(j.menu(&["File", "Manage", "Database…"]));
    assert!(j.click("Fields"), "the Fields tab");
    assert!(j.type_into("Name:", "Id"));
    assert!(j.click("Create"), "field Id");
    assert!(j.click("Relationships"), "the Relationships tab");
    assert!(j.press_label("occurrence Main"), "the occurrence Main");
    assert!(j.click("Duplicate"), "Duplicate");
    j.run(20);
    for _ in 0..2 {
        j.h.get_by_label("occurrence Main 2").click();
    }
    j.run(4);
    assert!(
        j.pick("Current File (\"Main\")", "Shop"),
        "Shop in Specify Table's sources"
    );
    j.run(3);
    assert!(j.click("orders"), "the other file's table");
    assert!(j.click("OK"), "Specify Table's OK");
    assert!(j.click("Add Relationship"), "Add Relationship");
    let tos: Vec<String> =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .collect();
    let (l, r) = (tos[tos.len() - 2].clone(), tos[tos.len() - 1].clone());
    assert!(j.pick(&r, "orders"), "the right table");
    assert!(j.pick(&l, "Main"), "the left table");
    assert!(j.press_label("Id"), "Id in Edit Relationship");
    assert!(j.press_label("Cust"), "the other file's Cust");
    assert!(j.click("Add"), "Add");
    let allow = "Allow creation of records in this table via this relationship";
    let right =
        j.h.query_all_by_label(allow)
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .map(|n| n.rect().center());
    press(&mut j.h, right.expect("allow creation"));
    assert!(j.click("OK"), "Edit Relationship's OK");
    assert!(j.click("OK"), "Manage Database's OK");
    j.run(3);
    assert!(j.app().manage_db.is_none(), "Manage Database still open");

    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.click(tr("Field/Control tool")), "the Field tool");
    j.draw_at(300.0, 60.0);
    assert!(j.click("Id"), "Id in Specify Field");
    assert!(j.click("OK"), "Specify Field's OK");
    assert!(j.click(tr("Portal tool")), "the Portal tool");
    j.draw_at(300.0, 140.0);
    assert!(j.pick("<Select>", "orders"), "orders in Portal Setup");
    assert!(j.click("OK"), "Portal Setup's OK");
    assert!(j.press_label("::Amount"), "the other file's Amount listed");
    assert!(j.click(tr("Move")), "Add Fields to Portal's Move");
    assert!(j.click("OK"), "Add Fields to Portal's OK");
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");

    assert!(j.menu(&["Records", "New Record"]));
    let id = j.table("Main").unwrap().field_by_name("Id").unwrap().id;
    let t = j.table("Main").unwrap().id;
    // Id's box is the one whose typing sets it.
    for at in j.content_inputs() {
        j.type_at(at, "1");
        j.h.key_press(egui::Key::Tab);
        j.run(2);
        if j.db().value(t, 0, id).to_text() == "1" {
            break;
        }
    }
    j.run(3);
    assert!(shows(&j, "301") && shows(&j, "103"), "{:?}", painted(&j));
    assert!(!shows(&j, "502"), "a record of customer 2");
    assert!(j.h.state_mut().commit());
    j.run(3);
    assert_eq!(std::fs::read(&other).unwrap(), before, "orders changed");
    let main = std::fs::read(&path).unwrap();

    j.type_at(box_of(&j, "301"), "350");
    j.h.key_press(egui::Key::Tab);
    j.run(2);
    assert_eq!(std::fs::read(&other).unwrap(), before, "before the commit");
    // The portal's empty row is its last box.
    let last = *j.content_inputs().last().unwrap();
    j.type_at(last, "77");
    j.h.key_press(egui::Key::Tab);
    j.run(2);
    assert!(j.h.state_mut().commit(), "{:?}", j.app().alert);
    j.run(3);
    let want = [("1", "350"), ("2", "502"), ("1", "103"), ("1", "77")];
    assert_eq!(
        rows(&other),
        want.map(|(c, a)| (c.to_string(), a.to_string()))
    );
    assert_eq!(std::fs::read(&path).unwrap(), main, "Main was written");

    j.reopen(&path);
    j.run(4);
    assert!(shows(&j, "350") && shows(&j, "77"), "{:?}", painted(&j));
    // This file holds its own record alone.
    let f = fmp12::File::open(&path).unwrap();
    let db = Database::load(&f).unwrap();
    assert_eq!(db.tables.len(), 1);
    assert_eq!(db.tables[0].records.len(), 1);
    let bytes = format!("{:?}", db.tables[0].records);
    assert!(!bytes.contains("350") && !bytes.contains("103"));
    j.finish();
}

/// The records of the file at `path` as (Cust, Amount), read from disk.
fn rows(path: &Path) -> Vec<(String, String)> {
    let db = Database::load(&fmp12::File::open(path).unwrap()).unwrap();
    let t = &db.tables[0];
    let id = |n: &str| t.field_by_name(n).unwrap().id;
    let (c, a) = (id("Cust"), id("Amount"));
    let v = |r: &engine::Record, f: u32| r.values.get(&f).cloned().unwrap_or_default();
    t.records.iter().map(|r| (v(r, c), v(r, a))).collect()
}

fn amounts(path: &Path) -> Vec<String> {
    rows(path).into_iter().map(|r| r.1).collect()
}

/// The middle of the text box holding `text`.
fn box_of(j: &J, text: &str) -> egui::Pos2 {
    let n =
        j.h.query_all_by_role(Role::TextInput)
            .chain(j.h.query_all_by_role(Role::MultilineTextInput));
    let mut n = n.filter(|n| n.accesskit_node().value().as_deref() == Some(text));
    let n = n
        .next()
        .unwrap_or_else(|| panic!("no box with {text}: {:?}", painted(j)));
    n.rect().center()
}

/// Main opened, its layout moved to the other file's table with its field
/// Amount on it. The table's id.
fn on_orders(j: &mut J, main: &Path) -> u32 {
    open(j, main);
    let to = orders_to(j);
    let table = j.db().table_of(to).unwrap().id;
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.menu(&["Layouts", "Layout Setup…"]));
    assert!(j.pick("main", "Orders"), "Orders in Layout Setup");
    assert!(j.click("OK"), "Layout Setup's OK");
    // The other file's fields are offered on it.
    assert!(j.click(tr("Field/Control tool")), "the Field tool");
    j.draw_at(300.0, 60.0);
    assert!(j.click("Amount"), "Amount in Specify Field");
    assert!(j.click("OK"), "Specify Field's OK");
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    j.run(3);
    assert!(shows(j, "301"), "{:?}", painted(j));
    assert_eq!(j.app().table(), Some(table));
    table
}

/// Types `text` over the amount shown, and leaves the field.
fn edit(j: &mut J, was: &str, text: &str) {
    let at = box_of(j, was);
    j.type_at(at, text);
    j.h.key_press(egui::Key::Tab);
    j.run(2);
}

/// The alert's button Revert Record.
fn revert(j: &mut J) {
    assert!(j.app().alert.is_some(), "no alert");
    assert!(j.click("Revert Record"), "Revert Record");
    j.run(4);
    assert!(!j.app().foreign_pending());
}

/// A layout on the other file's table: New, Duplicate, Delete and Revert
/// Record write the other file alone; Delete All Records is refused.
#[test]
fn menu_commands_write_another_files_table() {
    let (mut j, main, other) = start("ext_menu", Some(orders(None)));
    let table = on_orders(&mut j, &main);
    let own = std::fs::read(&main).unwrap();
    let found = |j: &mut J| j.h.state_mut().found(table).len();

    edit(&mut j, "301", "302");
    assert_eq!(amounts(&other), ["301", "502", "103"]);
    assert!(j.menu(&["Records", "Revert Record…"]));
    assert!(j.click("Revert"), "the question's Revert");
    j.run(3);
    assert!(shows(&j, "301"), "{:?}", painted(&j));
    assert_eq!(amounts(&other), ["301", "502", "103"]);
    assert_eq!(total(&j), "404");

    edit(&mut j, "301", "302");
    assert!(j.menu(&["Records", "New Record"]));
    j.run(3);
    assert_eq!(found(&mut j), 4);
    let at = *j.content_inputs().last().unwrap();
    j.type_at(at, "9");
    j.h.key_press(egui::Key::Tab);
    j.run(2);
    assert!(j.menu(&["Records", "Duplicate Record"]));
    assert!(j.h.state_mut().commit());
    assert_eq!(amounts(&other), ["302", "502", "103", "9", "9"]);
    assert_eq!(total(&j), "405", "Main's calculation");
    assert!(j.menu(&["Records", "Delete Record…"]));
    assert!(j.click("Delete"), "the confirmation");
    j.run(3);
    assert_eq!(amounts(&other), ["302", "502", "103", "9"]);
    assert_eq!(found(&mut j), 4);
    assert!(j.app().messages.is_empty());

    assert!(j.menu(&["Records", "Delete All Records…"]));
    assert!(j.click("Delete All"), "the confirmation");
    j.run(2);
    assert_eq!(j.app().messages.len(), 1, "no alert");
    assert_eq!((found(&mut j), amounts(&other).len()), (4, 4));
    j.h.state_mut().messages.clear();

    // Print…'s blank record: one page, no record added to either file.
    let c = script_ui::PrintChoice {
        records: script_ui::PrintRecords::Blank,
        blank_style: 1,
        ..Default::default()
    };
    j.h.state_mut().steps_ui.print_dialog = Some(c);
    j.run(2);
    assert!(j.click("OK"), "Print's OK");
    let (path, _) = j.app().steps_ui.printed.clone().expect("a blank page");
    let pdf = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let n = |k: &[u8]| pdf.windows(k.len()).filter(|w| *w == k).count();
    assert_eq!(n(b"/Type /Page") - n(b"/Type /Pages"), 1);
    assert_eq!((found(&mut j), amounts(&other).len()), (4, 4));
    assert_eq!(std::fs::read(&main).unwrap(), own, "Main was written");
    assert_eq!(j.db().tables.len(), 1);
    j.finish();
}

/// A file that is read-only, held by another program, open in another
/// window, or that cannot be replaced: the commit says so, both files stay
/// as they were, and the record can be reverted or committed later.
#[test]
fn another_file_that_cannot_be_written_is_left_alone() {
    let (mut j, main, other) = start("ext_refuse", Some(orders(None)));
    on_orders(&mut j, &main);
    let (own, before) = (
        std::fs::read(&main).unwrap(),
        std::fs::read(&other).unwrap(),
    );
    let refused = |j: &mut J, why: &str| {
        assert!(!j.h.state_mut().commit(), "{why}: committed");
        j.run(3);
        let text = j.app().alert.clone().expect(why).0;
        assert!(text.contains("orders") && text.contains(why), "{text}");
        assert_eq!(std::fs::read(&other).unwrap(), before, "{why}");
        assert_eq!(std::fs::read(&main).unwrap(), own, "{why}");
    };
    let read_only = |on: bool| {
        let mut p = std::fs::metadata(&other).unwrap().permissions();
        p.set_readonly(on);
        std::fs::set_permissions(&other, p).unwrap();
    };
    read_only(true);
    edit(&mut j, "301", "999");
    refused(&mut j, "read-only");
    read_only(false);
    revert(&mut j);
    assert!(shows(&j, "301"));

    #[cfg(windows)]
    {
        let held = std::fs::File::open(&other).unwrap();
        edit(&mut j, "301", "999");
        refused(&mut j, "another program");
        drop(held);
        revert(&mut j);
    }

    // The temporary file cannot be written.
    let tmp = other.with_file_name("orders.fmp12.basecraft-tmp");
    std::fs::create_dir(&tmp).unwrap();
    edit(&mut j, "301", "999");
    refused(&mut j, "were not saved");
    std::fs::remove_dir(&tmp).unwrap();
    revert(&mut j);
    // A record that cannot be deleted stays.
    std::fs::create_dir(&tmp).unwrap();
    assert!(j.menu(&["Records", "Delete Record…"]));
    assert!(j.click("Delete"), "the confirmation");
    j.run(3);
    assert_eq!(j.app().messages.len(), 1);
    j.h.state_mut().messages.clear();
    std::fs::remove_dir(&tmp).unwrap();
    j.run(3);
    assert!(shows(&j, "301"));
    assert_eq!(std::fs::read(&other).unwrap(), before);

    edit(&mut j, "301", "999");
    j.h.state_mut().open_path(&other);
    j.run(4);
    refused(&mut j, "another window");
    // Closed there: the same record is now committed.
    j.h.state_mut().others.clear();
    j.h.state_mut().alert = None;
    j.run(3);
    assert!(j.h.state_mut().commit(), "{:?}", j.app().alert);
    assert_eq!(amounts(&other), ["999", "502", "103"]);
    j.finish();
}

/// Another program sets the amount of record `r` of the file at `path`.
fn elsewhere(path: &Path, r: usize, value: &str) {
    std::thread::sleep(std::time::Duration::from_millis(30));
    let f = fmp12::File::open(path).unwrap();
    let mut db = Database::load(&f).unwrap();
    let t = db.tables[0].id;
    let amount = db.tables[0].field_by_name("Amount").unwrap().id;
    db.set_values(t, r, &[(amount, value.into())]);
    std::fs::write(path, db.save(&f).unwrap()).unwrap();
}

/// The other file changed on disk: read again when nothing is edited, not
/// written over when a record is.
#[test]
fn another_file_changed_on_disk_is_not_written_over() {
    let (mut j, main, other) = start("ext_disk", Some(orders(None)));
    on_orders(&mut j, &main);
    elsewhere(&other, 2, "104");
    j.run(3);
    assert_eq!(total(&j), "405", "not read again");

    edit(&mut j, "301", "999");
    elsewhere(&other, 2, "105");
    j.run(3);
    assert!(!j.h.state_mut().commit());
    j.run(2);
    assert_eq!(amounts(&other), ["301", "502", "105"]);
    revert(&mut j);
    assert_eq!(total(&j), "406", "not read again after the revert");
    edit(&mut j, "301", "999");
    assert!(j.h.state_mut().commit(), "{:?}", j.app().alert);
    assert_eq!(amounts(&other), ["999", "502", "105"]);
    j.finish();
}

/// Set Field [ `to`::Amount ; `to`::Amount + 1 ].
fn add_one(j: &J, to: &str) -> Step {
    let db = j.db();
    let o = db.occurrences.iter().find(|o| o.name == to).unwrap().id;
    let amount = db.table_of(o).unwrap().field_by_name("Amount").unwrap().id;
    let names = script::text::Names { db, scripts: &[] };
    let mut set = Step::new(id::SET_FIELD);
    set.params = StepParams::SetField {
        field: Some(fmp12::scripts::FieldRef {
            to: o,
            field: amount,
            repetition: 1,
        }),
        value: Some(names.compile(&format!("{to}::Amount + 1")).unwrap()),
        repetition: None,
    };
    set
}

/// Script 1, of these steps.
fn script_of(j: &mut J, steps: Vec<Step>) {
    let e = j.h.state_mut().engine.as_mut().unwrap();
    e.scripts = vec![Script {
        id: 1,
        name: "S".into(),
        steps,
        ..Default::default()
    }];
}

fn perform(j: &mut J, steps: Vec<Step>) {
    script_of(j, steps);
    j.h.state_mut().start_run(false, |e, h| e.start(h, 1, None));
    j.run(3);
}

/// A script's Set Field on the other file's record, left uncommitted, is
/// saved when it ends; one that cannot be written gives its error.
#[test]
fn a_scripts_edit_reaches_the_other_file() {
    let (mut j, main, other) = start("ext_script", Some(orders(None)));
    on_orders(&mut j, &main);
    let set = add_one(&j, "Orders");
    let mut commit = Step::new(id::COMMIT);
    commit.params = StepParams::Commit {
        skip_validation: false,
        dialog: false,
        force: false,
    };
    perform(&mut j, vec![set.clone()]);
    assert_eq!(amounts(&other), ["302", "502", "103"]);
    let tmp = other.with_file_name("orders.fmp12.basecraft-tmp");
    std::fs::create_dir(&tmp).unwrap();
    perform(&mut j, vec![set, commit]);
    assert_eq!(j.app().engine.as_ref().unwrap().last_error(), 800);
    std::fs::remove_dir(&tmp).unwrap();
    assert_eq!(amounts(&other), ["302", "502", "103"]);
    revert(&mut j);
    assert_eq!(total(&j), "405");
    j.finish();
}

/// The other file has no automatic login: BaseCraft's login dialog for
/// it. Four refusals, or Cancel, leave the table without data (212); the
/// right password opens it, and the current file stays open throughout.
#[test]
fn another_file_asks_for_its_own_login() {
    let before = orders(Some(("clerk", false)));
    let (mut j, main, other) = start("ext_login", Some(before.clone()));
    open(&mut j, &main);
    let to = orders_to(&j);
    assert_eq!(
        j.app().security.login.as_ref().map(|l| l.name.as_str()),
        Some("orders")
    );
    assert!(j.db().table_of(to).is_none(), "data before the login");
    assert!(j.type_into("Account Name:", "clerk"));
    for _ in 0..4 {
        assert!(j.app().security.login.is_some());
        log_in(&mut j, "no");
    }
    j.run(3);
    assert!(j.app().security.login.is_none(), "a 5th attempt");
    assert!(j.db().table_of(to).is_none());
    assert_eq!(j.db().external_error(to), Some(212));

    open(&mut j, &main);
    assert!(j.click("Cancel"));
    j.run(3);
    assert_eq!(j.db().external_error(to), Some(212));
    assert!(j.app().security.login.is_none(), "asked again");

    open(&mut j, &main);
    assert!(j.type_into("Account Name:", "clerk"));
    log_in(&mut j, "test123");
    j.run(3);
    assert_eq!(j.app().doc.as_ref().unwrap().name, "main");
    assert_eq!(total(&j), "404");
    assert_eq!(std::fs::read(&other).unwrap(), before);
    j.finish();
}

/// The current session's account opens the other file when it is valid
/// there, with no second dialog; an account that must change its password
/// is refused (the change would write the other file).
#[test]
fn the_sessions_account_is_tried_on_the_other_file() {
    let (mut j, main, other) = start("ext_same", Some(orders(Some(("clerk", false)))));
    let f = fmp12::File::from_bytes(std::fs::read(&main).unwrap()).unwrap();
    std::fs::write(&main, protect(&f, "clerk", false)).unwrap();
    let login = |j: &mut J| {
        open(j, &main);
        assert!(j.type_into("Account Name:", "clerk"));
        log_in(j, "test123");
        j.run(4);
    };
    login(&mut j);
    assert!(j.app().security.login.is_none(), "a second dialog");
    assert_eq!(total(&j), "404");

    let before = orders(Some(("clerk", true)));
    std::fs::write(&other, &before).unwrap();
    login(&mut j);
    assert!(j.app().security.login.is_some());
    assert!(j.type_into("Account Name:", "clerk"));
    log_in(&mut j, "test123");
    let l = j.app().security.login.as_ref().unwrap();
    assert!(l.change.is_none() && l.error.is_some());
    assert!(j.click("Cancel"));
    j.run(2);
    assert_eq!(j.db().external_error(orders_to(&j)), Some(212));
    assert_eq!(std::fs::read(&other).unwrap(), before);
    j.finish();
}

/// Missing, damaged and encrypted files, one that shows this file back, and
/// one open in another window: no crash, no loop, and one alert at most.
#[test]
fn the_other_file_may_be_missing_encrypted_or_a_cycle() {
    let (mut j, main, other) = start("ext_edge", None);
    open(&mut j, &main);
    let to = orders_to(&j);
    let state = |j: &J| (j.db().external_error(to), j.app().messages.len());
    assert_eq!(state(&j), (Some(100), 1), "missing");
    assert!(j.app().messages[0].1.contains("orders"));
    j.run(5);
    assert_eq!(j.app().messages.len(), 1, "the alert comes back");
    assert_eq!(j.db().tables[0].records.len(), 1);

    std::fs::write(&other, b"not a database").unwrap();
    open(&mut j, &main);
    assert_eq!(state(&j), (Some(802), 1), "damaged");

    let mut f = fmp12::File::from_bytes(orders(None)).unwrap();
    f.set_encryption(Some(fmp12::new_encryption("test123", "", "id").unwrap()));
    let bytes = f.bytes().to_vec();
    std::fs::write(&other, f.to_disk(bytes).unwrap()).unwrap();
    open(&mut j, &main);
    assert_eq!(state(&j), (Some(802), 1), "encrypted");

    // The other file is itself a main file whose source is this one.
    std::fs::write(&other, main_file("file:main")).unwrap();
    open(&mut j, &main);
    assert_eq!(state(&j), (Some(201), 0), "cycle");
    assert_eq!(j.db().table_of(to).unwrap().records.len(), 1);

    // Open in another window at the same time.
    let before = orders(None);
    std::fs::write(&other, &before).unwrap();
    open(&mut j, &other);
    j.h.state_mut().open_path(&main);
    j.run(6);
    assert_eq!(j.app().others.len(), 1);
    let a = j.app();
    let app = std::iter::once(a)
        .chain(&a.others)
        .find(|a| a.doc.as_ref().is_some_and(|d| d.name == "main"))
        .unwrap();
    let db = &app.doc.as_ref().unwrap().db;
    assert_eq!(db.table_of(to).unwrap().records.len(), 3);
    j.finish();
}

/// Layout edits the file does not have yet (it cannot be written) stay
/// when the data source is edited, which attaches the other file again.
#[test]
fn editing_a_source_keeps_unsaved_layout_edits() {
    let (mut j, main, _) = start("ext_unsaved", Some(orders(None)));
    let read_only = |on: bool| {
        let mut p = std::fs::metadata(&main).unwrap().permissions();
        p.set_readonly(on);
        std::fs::set_permissions(&main, p).unwrap();
    };
    read_only(true);
    open(&mut j, &main);
    assert_eq!(total(&j), "404");
    assert!(j.menu(&["Records", "New Record"]));
    j.run(3);
    let objects = |db: &Database| db.layouts.iter().map(|l| l.objects.len()).sum::<usize>();
    let before = objects(j.db());
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.click(tr("Field/Control tool")), "the Field tool");
    j.draw_at(300.0, 200.0);
    assert!(j.click("Id"), "Id in Specify Field");
    assert!(j.click("OK"), "Specify Field's OK");
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    j.run(3);
    assert!(j.app().write_failed, "the file was written");
    let edited = objects(j.db());
    assert!(edited > before, "no field added");

    assert!(j.menu(&["File", "Manage", "External Data Sources…"]));
    assert!(j.click("orders"), "the source");
    assert!(j.click("Edit..."), "Edit...");
    assert!(j.type_into("File Path", "file:gone; file:orders"));
    assert!(j.click("OK"), "the source editor's OK");
    assert!(j.click("OK"), "External Data Sources' OK");
    j.run(4);
    assert_eq!(total(&j), "404");
    let d = j.app().doc.as_ref().unwrap();
    assert_eq!(objects(&d.db), edited, "the layout edit is lost");
    let f = fmp12::File::from_bytes(saved_bytes(d, None).unwrap()).unwrap();
    assert_eq!(objects(&Database::load(&f).unwrap()), edited);
    read_only(false);
    j.finish();
}

/// Manage Database: a calculation on the other file's fields copied and
/// pasted keeps its formula, and a relationship to the other file made
/// after that paste is saved by OK.
#[test]
fn copy_paste_and_relate_to_another_files_table() {
    let _one = crate::fmclip::tests::ONE.lock();
    let (mut j, main, _) = start("ext_paste", Some(orders(None)));
    open(&mut j, &main);
    assert!(j.menu(&["File", "Manage", "Database…"]));
    assert!(j.click("Fields"), "the Fields tab");
    assert!(j.click("Total"), "the field Total");
    assert!(j.click("Copy"), "Copy");
    assert!(j.click("Paste"), "Paste");
    assert!(j.click("Relationships"), "the Relationships tab");
    assert!(j.press_label("occurrence Orders"), "the occurrence Orders");
    assert!(j.click("Duplicate"), "Duplicate");
    j.run(20);
    assert!(j.click("Add Relationship"), "Add Relationship");
    let tos: Vec<String> =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .collect();
    let (l, r) = (tos[tos.len() - 2].clone(), tos[tos.len() - 1].clone());
    assert!(j.pick(&r, "Orders 2"), "the right table");
    assert!(j.pick(&l, "main"), "the left table");
    assert!(j.press_label("Id"), "Id in Edit Relationship");
    assert!(j.press_label("Cust"), "the other file's Cust");
    assert!(j.click("Add"), "Add");
    assert!(j.click("OK"), "Edit Relationship's OK");
    assert!(j.click("OK"), "Manage Database's OK");
    j.run(3);
    assert!(j.app().manage_db.is_none(), "OK refused");

    let db = Database::load(&fmp12::File::open(&main).unwrap()).unwrap();
    assert_eq!(db.relationships.len(), 2);
    let t = &j.db().tables[0];
    let calcs: Vec<_> = t.fields.iter().filter(|f| f.calc.is_some()).collect();
    assert_eq!(calcs.len(), 2);
    assert_eq!(calcs[0].calc, calcs[1].calc, "the pasted formula");
    assert_eq!(j.db().value(t.id, 0, calcs[1].id).to_text(), "404");
    j.finish();
}

/// Save a Copy as XML and the design report name the other file's fields.
#[test]
fn xml_copy_and_design_report_name_another_files_fields() {
    let (mut j, main, _) = start("ext_xml", Some(orders(None)));
    open(&mut j, &main);
    let app = j.h.state_mut();
    let d = app.doc.as_ref().unwrap();
    let xml = script::xmlcopy::save_as_xml(&d.file, "main.fmp12", false, false).unwrap();
    assert!(xml.contains("Sum ( Orders::Amount )"), "{xml}");
    let mut step = fmp12::scripts::Step::new(fmp12::scripts::id::SET_VARIABLE);
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    step.params = fmp12::scripts::StepParams::SetVariable {
        name: "$x".into(),
        value: Some(names.compile("Max ( Orders::Amount )").unwrap()),
        repetition: None,
    };
    app.engine
        .as_mut()
        .unwrap()
        .scripts
        .push(fmp12::scripts::Script {
            id: 1,
            name: "S".into(),
            steps: vec![step],
            ..Default::default()
        });
    let dlg = crate::ddr::Dialog {
        files: vec![("main.fmp12".into(), true)],
        include: [true; 7],
        xml: true,
        auto_open: false,
    };
    let files = app.ddr_report("R", &dlg, "24/12/2026", "10:00:00");
    let text = |b: &[u8]| match b.starts_with(&[0xFF, 0xFE]) {
        true => {
            let u: Vec<u16> = b[2..]
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&u)
        }
        false => String::from_utf8_lossy(b).into_owned(),
    };
    let all: String = files.iter().map(|(_, b)| text(b)).collect();
    assert!(all.contains("Orders::Amount"));
    assert!(!all.contains("Field Missing"), "a field shown as missing");
    j.finish();
}

/// Main with two other files, orders and more: `(j, main, orders, more)`.
fn start_two(
    name: &str,
) -> (
    J,
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let (j, main, first) = start(name, Some(orders(None)));
    let b = main_with(&[("Orders", "file:orders"), ("More", "file:more")]);
    std::fs::write(&main, b).unwrap();
    let more = main.with_file_name("more.fmp12");
    std::fs::write(&more, orders(None)).unwrap();
    (j, main, first, more)
}

/// One other file read again leaves the commits made in the other one.
#[test]
fn a_file_read_again_keeps_the_commits_in_another() {
    let (mut j, main, first, more) = start_two("ext_two");
    on_orders(&mut j, &main);
    edit(&mut j, "301", "999");
    assert!(j.h.state_mut().commit(), "{:?}", j.app().alert);
    assert_eq!(amounts(&first), ["999", "502", "103"]);
    // Read again once the cursor is in no field.
    if let Some(f) = j.h.ctx.memory(|m| m.focused()) {
        j.h.ctx.memory_mut(|m| m.surrender_focus(f));
    }
    elsewhere(&more, 2, "104");
    j.run(3);
    let db = j.db();
    let sum = db.eval_source(
        "Sum ( More::Amount )",
        db.tables[0].id,
        db.occurrences[0].id,
        Some(0),
    );
    assert_eq!(sum.to_text(), "405", "not read again");
    assert!(shows(&j, "999"), "{:?}", painted(&j));
    assert!(j.menu(&["Records", "New Record"]));
    j.run(3);
    let at = *j.content_inputs().last().unwrap();
    j.type_at(at, "9");
    j.h.key_press(egui::Key::Tab);
    j.run(2);
    assert!(j.h.state_mut().commit(), "{:?}", j.app().alert);
    assert_eq!(amounts(&first), ["999", "502", "103", "9"]);
    assert_eq!(amounts(&more), ["301", "502", "104"]);
    j.finish();
}

/// Commit Transaction with two other files: neither is written when the
/// second is seen not to be writable; when its write itself fails, the
/// error detail names the first, already saved.
#[test]
fn a_transaction_checks_every_other_file_first() {
    let (mut j, main, first, more) = start_two("ext_both");
    open(&mut j, &main);
    let steps = vec![
        Step::new(id::OPEN_TRANSACTION),
        add_one(&j, "Orders"),
        add_one(&j, "More"),
        Step::new(id::COMMIT_TRANSACTION),
    ];
    let read_only = |on: bool| {
        let mut p = std::fs::metadata(&more).unwrap().permissions();
        p.set_readonly(on);
        std::fs::set_permissions(&more, p).unwrap();
    };
    let detail = |j: &mut J| {
        let names = script::text::Names {
            db: j.db(),
            scripts: &[],
        };
        let c = names.compile("Get ( LastErrorDetail )").unwrap();
        let mut set = Step::new(id::SET_VARIABLE);
        set.params = StepParams::SetVariable {
            name: "$$detail".into(),
            value: Some(c),
            repetition: None,
        };
        set
    };
    let mut told = steps.clone();
    told.push(detail(&mut j));
    let was = ["301", "502", "103"];
    read_only(true);
    perform(&mut j, told.clone());
    read_only(false);
    let said = |j: &J| j.global("$$detail").unwrap_or_default();
    assert!(said(&j).contains("“more” is read-only."), "{}", said(&j));
    assert_eq!(
        (amounts(&first), amounts(&more)),
        (
            was.map(String::from).to_vec(),
            was.map(String::from).to_vec()
        )
    );
    assert!(!j.app().foreign_pending());
    assert_eq!(total(&j), "404", "not reverted");

    let tmp = more.with_file_name("more.fmp12.basecraft-tmp");
    std::fs::create_dir(&tmp).unwrap();
    perform(&mut j, told);
    std::fs::remove_dir(&tmp).unwrap();
    assert!(said(&j).contains("Already saved: orders."), "{}", said(&j));
    assert_eq!(amounts(&first), ["302", "502", "103"]);
    assert_eq!(amounts(&more), was);
    assert_eq!(total(&j), "405", "as on disk");

    perform(&mut j, steps);
    assert_eq!(amounts(&first), ["303", "502", "103"]);
    assert_eq!(amounts(&more), ["302", "502", "103"]);
    j.finish();
}

/// A new record's serial on commit is written, though only the other
/// file's portal was typed into.
#[test]
fn a_new_records_serial_is_kept_when_only_the_portal_is_typed_into() {
    use fmstore::{fields, options::Options};
    let (mut j, main, other) = start("ext_serial", Some(orders(None)));
    let f = fmp12::File::open(&main).unwrap();
    let t = Database::load(&f).unwrap().tables[0].id;
    let mut b = f.bytes().to_vec();
    let mut spec = fields::NewField::standard(fields::DataType::Number);
    spec.options = Options::PLAIN
        .with_serial_on_commit(true)
        .with_serial_increment(1);
    spec.side.next_serial = Some("7".into());
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    fields::create_field(&mut b, t, "No", &spec, who, Default::default()).unwrap();
    std::fs::write(&main, b).unwrap();
    open(&mut j, &main);
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.click(tr("Portal tool")), "the Portal tool");
    j.draw_at(300.0, 140.0);
    assert!(j.pick("<Select>", "Orders"), "Orders in Portal Setup");
    assert!(j.click("OK"), "Portal Setup's OK");
    assert!(j.press_label("::Amount"), "the other file's Amount listed");
    assert!(j.click(tr("Move")), "Add Fields to Portal's Move");
    assert!(j.click("OK"), "Add Fields to Portal's OK");
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    assert!(j.menu(&["Records", "New Record"]));
    j.run(3);
    assert!(!j.app().dirty && j.app().created.is_some());
    edit(&mut j, "301", "350");
    assert!(j.h.state_mut().commit(), "{:?}", j.app().alert);
    j.run(3);
    assert_eq!(amounts(&other), ["350", "502", "103"]);
    let db = Database::load(&fmp12::File::open(&main).unwrap()).unwrap();
    let no = db.tables[0].field_by_name("No").unwrap();
    assert_eq!(db.value(t, 1, no.id).to_text(), "7");
    assert_eq!(no.def.serial_next, "8");
    // Revert Record takes back the new record and the portal's typing.
    assert!(j.menu(&["Records", "New Record"]));
    j.run(3);
    edit(&mut j, "350", "360");
    assert!(j.app().foreign_pending() && j.app().created.is_some());
    j.h.state_mut().revert_record();
    j.run(3);
    assert!(!j.app().foreign_pending() && j.app().created.is_none());
    assert_eq!(j.db().tables[0].records.len(), 2);
    assert!(shows(&j, "350"), "{:?}", painted(&j));
    assert_eq!(amounts(&other), ["350", "502", "103"]);
    j.finish();
}

/// External Data Sources commits what is being edited first: a source
/// edited is read again. It does not open over a refused commit, and a
/// source is not changed over a pending one.
#[test]
fn editing_a_source_commits_another_files_record_first() {
    let (mut j, main, other) = start("ext_source", Some(orders(None)));
    on_orders(&mut j, &main);
    edit(&mut j, "301", "999");
    let source = *j.db().external.keys().next().unwrap();
    let app = j.h.state_mut();
    assert!(app.set_data_source(source, "orders", "file:gone").is_err());
    assert!(app.delete_data_source(source).is_err());
    let held = other.with_file_name("orders.fmp12.basecraft-tmp");
    std::fs::create_dir(&held).unwrap();
    assert!(j.menu(&["File", "Manage", "External Data Sources…"]));
    j.run(2);
    assert!(!crate::sources_ui::is_open(&j.h.ctx) && j.app().alert.is_some());
    std::fs::remove_dir(&held).unwrap();
    j.h.state_mut().alert = None;
    j.run(2);
    assert!(j.app().foreign_pending());

    assert!(j.menu(&["File", "Manage", "External Data Sources…"]));
    assert_eq!(amounts(&other), ["999", "502", "103"]);
    assert!(j.click("orders"), "the source");
    assert!(j.click("Edit..."), "Edit...");
    assert!(j.type_into("File Path", "file:gone; file:orders"));
    assert!(j.click("OK"), "the source editor's OK");
    assert!(j.click("OK"), "External Data Sources' OK");
    j.run(4);
    assert_eq!(total(&j), "1102");
    j.finish();
}

/// Delete Record deletes the record it was asked for, though the commit's
/// OnRecordCommit script deletes one before it.
#[test]
fn delete_record_follows_the_record_past_the_commits_script() {
    let (mut j, main, other) = start("ext_trigger", Some(orders(None)));
    let table = on_orders(&mut j, &main);
    let mut delete = Step::new(id::DELETE_RECORD);
    delete.params = StepParams::Records {
        dialog: false,
        count: None,
    };
    script_of(&mut j, vec![delete]);
    let app = j.h.state_mut();
    let layout = app.doc.as_ref().unwrap().layouts[app.layout].id;
    let on_commit = fmp12::triggers::Trigger {
        event: event::RECORD_COMMIT,
        script: 1,
        modes: fmp12::triggers::mode::BROWSE,
        parameter: None,
    };
    let d = app.doc.as_mut().unwrap();
    d.triggers.layouts.insert(layout, vec![on_commit]);
    edit(&mut j, "301", "999");
    // The script deletes the first record, shown; the second is asked for.
    j.h.state_mut().delete_foreign(table, 1);
    j.run(3);
    assert_eq!(amounts(&other), ["103"]);
    // The record asked for is the one the script deletes: no other goes.
    edit(&mut j, "103", "104");
    j.h.state_mut().delete_foreign(table, 0);
    j.run(3);
    assert!(amounts(&other).is_empty());
    j.finish();
}
