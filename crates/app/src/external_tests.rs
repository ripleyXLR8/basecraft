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

/// main.fmp12's bytes: Id (one record, 1) and Total (Sum of the other
/// file's amounts), occurrence « Orders » of table 1 of source « orders »
/// at `path`, related by Id, creation allowed; its layout shows Orders.
fn main_file(path: &str) -> Vec<u8> {
    let f = fmp12::File::from_bytes(crate::launch::blank_file("main").unwrap()).unwrap();
    let mut b = f.bytes().to_vec();
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let lines = [fmstore::occurrences::SourcePath::parse(path)];
    let src = fmstore::occurrences::add_source(&mut b, "orders", &lines, who, Default::default())
        .unwrap();
    let mut f = f.replaced(b).unwrap();
    let mut db = Database::load(&f).unwrap();
    let (t, here) = (db.tables[0].id, db.occurrences[0].id);
    let id = db
        .add_field(&mut f, t, &FieldSpec::new("Id", DataType::Number))
        .unwrap();
    let r = db.new_record(t).unwrap();
    db.set_values(t, r, &[(id, "1".into())]);
    // The other file's table as this one will see it.
    let o = fmp12::File::from_bytes(orders(None)).unwrap();
    let other = Database::load(&o).unwrap();
    let ext = fmp12::graph::external_id(src, other.tables[0].id);
    let to = db.add_occurrence(&mut f, ext, "Orders").unwrap();
    let locale = db.locale.clone();
    let open = std::sync::Arc::new(other.into_external(src, &locale));
    db.attach_external(&mut f, [(src, Ok(open.clone()))].into())
        .unwrap();
    let cust = open.tables[0].field_by_name("Cust").unwrap().id;
    let mut rel = RelationshipSpec::equal(here, id, to, cust);
    rel.right_options.create = true;
    db.add_relationship(&mut f, &rel).unwrap();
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
/// relationship, a portal; the other file's records show, are not
/// editable, and its bytes never change.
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
    let boxes = j.content_inputs().len();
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
    // No box to type in, and no empty row to create a record in.
    assert_eq!(j.content_inputs().len(), boxes, "an editable portal field");

    j.reopen(&path);
    j.run(4);
    assert!(shows(&j, "301") && shows(&j, "103"), "{:?}", painted(&j));
    assert_eq!(std::fs::read(&other).unwrap(), before, "orders changed");
    // This file holds its own record alone.
    let f = fmp12::File::open(&path).unwrap();
    let db = Database::load(&f).unwrap();
    assert_eq!(db.tables.len(), 1);
    assert_eq!(db.tables[0].records.len(), 1);
    let bytes = format!("{:?}", db.tables[0].records);
    assert!(!bytes.contains("301") && !bytes.contains("103"));
    j.finish();
}

/// A layout on the other file's table: found set, records, and the menu
/// commands that would write are refused with the privileges' alert.
#[test]
fn menu_commands_do_not_write_another_files_table() {
    let before = orders(None);
    let (mut j, main, other) = start("ext_menu", Some(before.clone()));
    open(&mut j, &main);
    let to = orders_to(&j);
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
    assert!(shows(&j, "301"), "{:?}", painted(&j));
    assert_eq!(j.app().table(), Some(table));
    // Print…'s blank record: one page more than none, its fields empty.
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
    assert_eq!(j.db().table(table).unwrap().records.len(), 3);
    let own = format!("{:?}", j.db().tables);
    for path in [
        &["Records", "New Record"][..],
        &["Records", "Duplicate Record"],
        &["Records", "Delete Record…"],
        &["Records", "Delete All Records…"],
    ] {
        j.h.state_mut().messages.clear();
        assert!(j.menu(path), "{path:?}");
        if path[1].starts_with("Delete") {
            let ok = ["Delete All", "Delete"].iter().any(|b| j.click(b));
            assert!(ok, "the confirmation of {path:?}");
        }
        j.run(2);
        assert_eq!(j.app().messages.len(), 1, "no alert for {path:?}");
        j.h.state_mut().messages.clear();
        assert_eq!(j.db().table(table).unwrap().records.len(), 3, "{path:?}");
        assert_eq!(j.h.state_mut().found(table).len(), 3, "{path:?}");
    }
    assert_eq!(format!("{:?}", j.db().tables), own);
    assert_eq!(std::fs::read(&other).unwrap(), before);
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
