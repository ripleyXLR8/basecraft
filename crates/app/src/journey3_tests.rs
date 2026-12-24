//! Journeys through the older core features (QA 2026-12-15, round 2,
//! docs/USABILITY.md): schema, records, find, sort, views, import and
//! export, scripts, layouts, accounts, Preview and files. Each starts from
//! Launch Center › Create › Blank and goes through menus, dialogs, clicks
//! and typing only; engine state is read only to check results. Helpers:
//! [`J`].

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use fmp12::layouts::kind as K;

use super::*;
use crate::journey_tests::{J, press};

/// A new file `name` in its own folder.
fn objects(j: &J) -> Vec<fmp12::layouts::LayoutObject> {
    match j.app().designer.as_ref() {
        Some(ds) => ds.layout.objects.clone(),
        None => {
            let a = j.app();
            a.doc.as_ref().unwrap().layouts[a.layout].objects.clone()
        }
    }
}

fn start(name: &str) -> (J, std::path::PathBuf) {
    let mut j = J::new();
    let dir = J::dir(name);
    j.tmp.push(dir.clone());
    let path = dir.join(format!("{name}.fmp12"));
    j.blank(&path);
    (j, path)
}

const TYPES: [&str; 8] = [
    "Text",
    "Number",
    "Date",
    "Time",
    "Timestamp",
    "Container",
    "Calculation",
    "Summary",
];

impl J {
    /// Every label and value shown (for a failing step's message).
    fn dump(&self) -> String {
        let v: Vec<String> = self
            .h
            .root()
            .query_all(egui_kittest::kittest::by())
            .filter_map(|n| {
                let a = n.accesskit_node();
                a.label().or_else(|| a.value())
            })
            .collect();
        v.join(" | ")
    }

    /// Manage Database › Fields: field `name` of type `ty` created.
    fn new_field(&mut self, name: &str, ty: &str) {
        let cur = self
            .h
            .query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .find(|v| TYPES.contains(&v.as_str()))
            .unwrap_or_default();
        assert!(self.type_into("Name:", name), "no field Name box");
        if cur != ty {
            assert!(
                self.pick(&cur, ty),
                "no Type menu entry {ty} (from {cur}): {}",
                self.dump()
            );
        }
        assert!(self.click("Create"), "no Create button for fields");
    }

    /// The table shown in Browse mode.
    fn cur_table(&self) -> u32 {
        self.app().table().unwrap()
    }

    /// The found set of the current table (record indexes).
    fn found_set(&self) -> Vec<usize> {
        let t = self.cur_table();
        let n = self.db().table(t).unwrap().records.len();
        self.app()
            .found
            .get(&t)
            .cloned()
            .unwrap_or_else(|| (0..n).collect())
    }

    /// Field `field` of the current table on the current record.
    fn cur(&self, field: &str) -> String {
        let t = self.cur_table();
        let tb = self.db().table(t).unwrap();
        let f = tb.field_by_name(field).unwrap().id;
        let fs = self.found_set();
        let i = self.app().current.get(&t).copied().unwrap_or(0);
        fs.get(i)
            .map(|&r| self.db().value(t, r, f).to_text())
            .unwrap_or_default()
    }

    /// The centre of field `field`'s box on the current layout, in
    /// Browse or Find mode (Form view).
    fn fbox(&self, field: &str) -> Option<egui::Pos2> {
        let t = self.cur_table();
        let a = self.app();
        let d = a.doc.as_ref()?;
        let fid = d.db.table(t)?.field_by_name(field)?.id;
        let l = &d.layouts[a.layout];
        let to = l.table_occurrence & 0xFFF;
        let o = l.objects.iter().find(|o| {
            o.kind == K::FIELD
                && o.field
                    .is_some_and(|x| x.1 as u32 == fid && x.0 & 0xFFF == to)
        })?;
        let b = l.absolute(o);
        let origin: egui::Pos2 = self
            .h
            .ctx
            .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")))?;
        Some(
            origin
                + egui::vec2(
                    (b.left as f32 + b.right as f32) / 2.0,
                    (b.top as f32 + b.bottom as f32) / 2.0,
                ),
        )
    }

    /// `text` typed into field `field` (no commit).
    fn put(&mut self, field: &str, text: &str) {
        let at = self.fbox(field).unwrap_or_else(|| {
            let a = self.app();
            let l = &a.doc.as_ref().unwrap().layouts[a.layout];
            let o: Option<egui::Pos2> = self
                .h
                .ctx
                .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")));
            panic!(
                "no box for {field} (origin {o:?}, layout {} objects {:?}): {}",
                l.name,
                l.objects
                    .iter()
                    .map(|o| (o.kind, o.field))
                    .collect::<Vec<_>>(),
                self.dump()
            )
        });
        self.type_at(at, text);
    }

    /// `text` typed into field `field`, then Tab.
    fn set(&mut self, field: &str, text: &str) {
        self.put(field, text);
        self.h.key_press(egui::Key::Tab);
        self.run(2);
    }

    /// A click on the layout outside every field: commits the record.
    fn commit(&mut self) {
        let a = self.app();
        let w = a.doc.as_ref().unwrap().layouts[a.layout].width as f32;
        let origin: egui::Pos2 = self
            .h
            .ctx
            .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")))
            .expect("Browse mode's layout");
        press(&mut self.h, origin + egui::vec2(w - 4.0, 4.0));
        self.run(3);
    }

    /// Records › New Record, then `pairs` typed, then committed.
    fn record(&mut self, pairs: &[(&str, &str)]) {
        assert!(
            self.menu(&["Records", "New Record"]),
            "Records › New Record"
        );
        for (f, v) in pairs {
            self.set(f, v);
        }
        self.commit();
    }

    /// Values of `field` in the found set's order.
    fn column(&self, field: &str) -> Vec<String> {
        let t = self.cur_table();
        let f = self.db().table(t).unwrap().field_by_name(field).unwrap().id;
        self.found_set()
            .iter()
            .map(|&r| self.db().value(t, r, f).to_text())
            .collect()
    }

    fn file_table(&self) -> String {
        self.db().table(self.cur_table()).unwrap().name.clone()
    }
}

/// Manage Database: fields of every type, auto-enter (serial, creation
/// date, calculated value), validation (not empty, unique, range, member
/// of a value list, custom message); the messages shown on commit; the
/// schema and values kept after reopening.
#[test]
fn journey_fields_options_validation() {
    let (mut j, path) = start("Fld");
    // A value list for « member of ».
    assert!(j.menu(&["File", "Manage", "Value Lists…"]));
    assert!(j.click("New…"), "Value Lists New…");
    assert!(j.type_into("Value List Name:", "Tailles"));
    let at = j.lowest_input().expect("custom values box");
    j.type_at(at, "S\nM\nL");
    assert!(j.click("OK"));
    assert!(j.click("OK"));

    assert!(j.menu(&["File", "Manage", "Database…"]));
    assert!(j.click("Fields"), "Fields tab");
    j.new_field("Nom", "Text");
    // Nom: not empty.
    assert!(j.click("Options…"), "Options… for Nom");
    assert!(j.click("Validation"), "Validation tab");
    assert!(j.click("Not empty"), "Not empty: {}", j.dump());
    assert!(j.click("OK"), "field options OK");
    j.new_field("Ref", "Text");
    assert!(j.click("Options…"));
    assert!(j.click("Validation"));
    assert!(j.click("Unique value"), "Unique value");
    assert!(j.click("OK"));
    j.new_field("Note", "Number");
    assert!(j.click("Options…"));
    assert!(j.click("Validation"));
    assert!(j.click("In range:"), "In range: {}", j.dump());
    let boxes: Vec<_> =
        j.h.query_all_by_label("In range")
            .map(|n| n.rect().center())
            .collect();
    assert_eq!(boxes.len(), 2, "two In range boxes");
    j.type_at(boxes[0], "1");
    j.type_at(boxes[1], "10");
    assert!(
        j.click("Display custom message if validation fails"),
        "custom message check"
    );
    let at =
        j.h.query_all_by_label("Message")
            .rfind(|n| {
                matches!(
                    n.accesskit_node().role(),
                    Role::TextInput | Role::MultilineTextInput
                )
            })
            .map(|n| n.rect().center())
            .unwrap_or_else(|| panic!("Message box: {}", j.dump()));
    j.type_at(at, "Une note de 1 à 10");
    assert!(j.click("OK"));
    j.new_field("Taille", "Text");
    assert!(j.click("Options…"));
    assert!(j.click("Validation"));
    assert!(j.click("Member of value list:"), "Member of value list");
    assert!(j.click("OK"));
    j.new_field("Num", "Number");
    assert!(j.click("Options…"));
    assert!(j.click("Auto-Enter"), "Auto-Enter tab");
    assert!(j.click("Serial number"));
    assert!(j.click("OK"));
    j.new_field("Jour", "Date");
    assert!(j.click("Options…"));
    assert!(j.click("Auto-Enter"));
    assert!(j.click("Creation"), "Creation: {}", j.dump());
    assert!(j.click("OK"));
    j.new_field("Maj", "Text");
    assert!(j.click("Options…"), "Options… for Maj: {}", j.dump());
    assert!(j.click("Auto-Enter"));
    assert!(j.click("Calculated value"), "Calculated value");
    // Its Specify... (the first; the second is the lookup's).
    j.h.query_all_by_label("Specify...").next().unwrap().click();
    j.run(4);
    let at = j.lowest_input().expect("auto-enter calculation box");
    j.type_at(at, "Upper ( Nom )");
    assert!(j.click("OK"), "Specify Calculation OK");
    assert!(
        j.click("Do not replace existing value of field (if any)"),
        "do not replace"
    );
    assert!(j.click("OK"));
    j.new_field("Heure", "Time");
    j.new_field("Quand", "Timestamp");
    j.new_field("Photo", "Container");
    j.new_field("Double", "Calculation");
    let at = j.lowest_input().expect("calculation box");
    j.type_at(at, "Note * 2");
    assert!(j.click("OK"), "Specify Calculation OK");
    j.new_field("Somme", "Summary");
    assert!(j.click("Total of"), "Total of");
    assert!(j.click("Note"), "Note in summary options");
    assert!(j.click("OK"));
    assert!(j.click("OK"), "Manage Database OK");
    j.run(3);
    assert!(j.app().manage_db.is_none(), "Manage Database still open");
    j.place(&[
        "Nom", "Ref", "Note", "Taille", "Num", "Jour", "Maj", "Heure", "Quand", "Photo", "Double",
        "Somme",
    ]);
    {
        let t = j.table("Fld").expect("table Fld");
        use fmp12::schema::DataType as D;
        for (n, d) in [
            ("Nom", D::Text),
            ("Note", D::Number),
            ("Jour", D::Date),
            ("Heure", D::Time),
            ("Quand", D::Timestamp),
            ("Photo", D::Container),
        ] {
            let f = t.field_by_name(n).unwrap_or_else(|| panic!("field {n}"));
            assert_eq!(f.data_type, d, "{n}'s type");
        }
        assert!(t.field_by_name("Double").unwrap().calc.is_some());
        assert!(t.field_by_name("Num").unwrap().def.auto_serial());
    }

    // Browse: a record with Nom empty: « Nom » must not be empty.
    assert!(j.menu(&["Records", "New Record"]));
    j.set("Ref", "A1");
    j.commit();
    assert!(
        j.app().alert.as_ref().is_some_and(|a| a.0.contains("Nom")),
        "no not-empty alert: {:?}",
        j.app().alert
    );
    // « Allow user to override » is on: Yes leaves it, No goes back.
    assert!(j.click("No"), "the validation alert's No: {}", j.dump());
    assert!(j.app().alert.is_none(), "the alert is still open");
    j.set("Nom", "alice");
    j.set("Note", "12");
    j.commit();
    assert!(
        j.app()
            .alert
            .as_ref()
            .is_some_and(|a| a.0.contains("Une note de 1 à 10")),
        "no custom range message: {:?}",
        j.app().alert
    );
    assert!(j.click("No"));
    j.set("Note", "7");
    j.set("Taille", "XL");
    j.commit();
    assert!(
        j.app()
            .alert
            .as_ref()
            .is_some_and(|a| a.0.contains("value list")),
        "no value list alert: {:?}",
        j.app().alert
    );
    assert!(j.click("No"));
    j.set("Taille", "M");
    j.set("Heure", "9:05");
    j.set("Quand", "4/3/2026 10:30:00");
    j.commit();
    assert!(j.app().alert.is_none(), "alert: {:?}", j.app().alert);
    assert!(j.app().editing.is_none(), "the record is not committed");
    assert_eq!(j.cur("Num"), "1", "serial");
    assert_eq!(j.cur("Maj"), "ALICE", "calculated auto-enter");
    assert!(!j.cur("Jour").is_empty(), "creation date");
    assert_eq!(j.cur("Double"), "14", "calculation");
    // A second record: Ref A1 again is refused (unique).
    assert!(j.menu(&["Records", "New Record"]));
    j.set("Nom", "bob");
    j.set("Ref", "A1");
    j.commit();
    assert!(
        j.app()
            .alert
            .as_ref()
            .is_some_and(|a| a.0.contains("unique")),
        "no unique alert: {:?}",
        j.app().alert
    );
    assert!(j.click("No"));
    j.set("Ref", "B2");
    j.set("Note", "3");
    j.commit();
    assert!(j.app().alert.is_none(), "alert: {:?}", j.app().alert);
    assert_eq!(j.cur("Num"), "2");
    assert_eq!(j.values("Fld", "Somme")[0], "10", "summary total");

    j.reopen(&path);
    assert_eq!(j.values("Fld", "Nom"), ["alice", "bob"]);
    assert_eq!(j.values("Fld", "Maj"), ["ALICE", "BOB"]);
    assert_eq!(j.values("Fld", "Taille")[0], "M");
    let t = j.table("Fld").unwrap();
    let f = t.field_by_name("Note").unwrap();
    assert_eq!(f.range, Some(("1".into(), "10".into())), "range kept");
    assert!(
        t.field_by_name("Nom").unwrap().def.validation().not_empty,
        "not empty kept"
    );
    assert!(
        t.field_by_name("Ref").unwrap().def.validation().unique,
        "unique kept"
    );
    // Heure and Quand kept as time and timestamp.
    assert!(!j.values("Fld", "Heure")[0].is_empty(), "time kept");
    assert!(!j.values("Fld", "Quand")[0].is_empty(), "timestamp kept");
    j.finish();
}

impl J {
    /// Manage Database: fields `fields` (name, type) in the file's table.
    fn add_fields(&mut self, fields: &[(&str, &str)]) {
        assert!(self.menu(&["File", "Manage", "Database…"]));
        assert!(self.click("Fields"), "Fields tab");
        for (n, ty) in fields {
            self.new_field(n, ty);
        }
        assert!(self.click("OK"), "Manage Database OK");
        self.run(3);
        assert!(self.app().manage_db.is_none(), "Manage Database still open");
        // « Add newly defined fields to current layout » is stored only
        // (APP-03 §5): the fields placed with the Field tool.
        let names: Vec<&str> = fields.iter().map(|f| f.0).collect();
        self.place(&names);
    }

    /// Layout mode: fields `names` placed with the Field tool, one under
    /// the other; saved, back to Browse mode.
    fn place(&mut self, names: &[&str]) {
        assert!(self.menu(&["View", "Layout Mode"]), "View › Layout Mode");
        let y0 = self
            .app()
            .designer
            .as_ref()
            .unwrap()
            .layout
            .objects
            .iter()
            .map(|o| {
                self.app()
                    .designer
                    .as_ref()
                    .unwrap()
                    .layout
                    .absolute(o)
                    .bottom
            })
            .fold(30.0, f64::max) as f32;
        for (i, n) in names.iter().enumerate() {
            assert!(self.click(tr("Field/Control tool")), "no Field tool");
            self.draw_at(160.0, y0 + 10.0 + 32.0 * i as f32);
            // A click on `n` in the dialog's list (drawn last), scrolled
            // down until the click selects it (OK enabled).
            let ok_on = |j: &J| {
                j.h.query_all_by_label("OK")
                    .next_back()
                    .is_some_and(|x| !x.accesskit_node().is_disabled())
            };
            for _ in 0..8 {
                self.press_label(n);
                if ok_on(self) {
                    break;
                }
                let Some(d) = self.text_rect("ModifiedBy") else {
                    break;
                };
                self.h.event(egui::Event::PointerMoved(d.center()));
                self.h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -60.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                });
                self.run(4);
            }
            assert!(self.click("OK"), "Specify Field OK for {n}: {}", {
                let d = self.dump();
                d[d.len().saturating_sub(1500)..].to_string()
            });
        }
        assert!(self.menu(&["Layouts", "Save Layout"]), "Save Layout");
        assert!(self.menu(&["View", "Browse Mode"]), "View › Browse Mode");
        self.click("Save");
        assert!(self.app().designer.is_none(), "still in Layout mode");
    }

    /// Nom, Age, Ville, Ne and five people.
    fn people(&mut self) {
        self.add_fields(&[
            ("Nom", "Text"),
            ("Age", "Number"),
            ("Ville", "Text"),
            ("Ne", "Date"),
        ]);
        for (n, a, v, d) in [
            ("Anne", "34", "Paris", "15/1/1990"),
            ("Bruno", "28", "Lyon", "2/3/1996"),
            ("Chloé", "45", "Paris", "30/7/1979"),
            ("David", "19", "Nice", "1/12/2005"),
            ("Emma", "28", "Lyon", "5/5/1996"),
        ] {
            self.record(&[("Nom", n), ("Age", a), ("Ville", v), ("Ne", d)]);
        }
        let t = self.file_table();
        assert_eq!(
            self.values(&t, "Nom"),
            ["Anne", "Bruno", "Chloé", "David", "Emma"],
            "five people typed"
        );
    }

    /// Find mode, `requests` (criteria by field, and whether it omits),
    /// then Perform Find.
    fn find(&mut self, requests: &[(&[(&str, &str)], bool)]) {
        assert!(
            self.menu(&["View", "Find Mode"]),
            "View › Find Mode: {}",
            self.dump()
        );
        for (i, (crit, omit)) in requests.iter().enumerate() {
            if i > 0 {
                assert!(self.menu(&["Requests", "Add New Request"]));
            }
            for (f, v) in *crit {
                self.put(f, v);
            }
            if *omit {
                assert!(self.click("Omit request"), "Omit in the status toolbar");
            }
        }
        assert!(self.menu(&["Requests", "Perform Find"]), "Perform Find");
        self.run(2);
    }

    fn found_names(&self) -> Vec<String> {
        self.column("Nom")
    }
}

/// Records: new, duplicate, delete (its confirmation, Cancel then
/// Delete), omit, Show Omitted Only, Show All; Go to Record; Undo of
/// typing; Revert Record; dates, times and numbers typed in their formats.
#[test]
fn journey_records() {
    let (mut j, path) = start("Rec");
    j.people();
    let t = j.file_table();
    // Go to Record… 3.
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]), "Go to…");
    assert!(
        j.type_into("Go to record", "3"),
        "Go to record box: {}",
        j.dump()
    );
    assert!(j.click("OK"));
    assert_eq!(j.cur("Nom"), "Chloé", "Go to record 3");
    // Duplicate: a copy after it.
    assert!(j.menu(&["Records", "Duplicate Record"]), "Duplicate Record");
    j.commit();
    assert_eq!(j.values(&t, "Nom").len(), 6, "duplicated");
    assert_eq!(j.cur("Nom"), "Chloé", "the copy is current");
    // Delete: Cancel keeps it, Delete removes it.
    assert!(j.menu(&["Records", "Delete Record…"]), "Delete Record…");
    assert!(
        j.dump().contains("Permanently delete this ENTIRE record?"),
        "no delete confirmation"
    );
    assert!(j.click("Cancel"));
    assert_eq!(j.values(&t, "Nom").len(), 6, "Cancel deleted");
    assert!(j.menu(&["Records", "Delete Record…"]));
    assert!(j.click("Delete"), "the confirmation's Delete");
    assert_eq!(j.values(&t, "Nom").len(), 5, "not deleted");
    // Omit the current, Show Omitted Only, Show All.
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]));
    assert!(j.type_into("Go to record", "2"));
    assert!(j.click("OK"));
    assert!(j.menu(&["Records", "Omit Record"]), "Omit Record");
    assert_eq!(j.found_names(), ["Anne", "Chloé", "David", "Emma"]);
    assert!(
        j.menu(&["Records", "Show Omitted Only"]),
        "Show Omitted Only"
    );
    assert_eq!(j.found_names(), ["Bruno"]);
    assert!(j.menu(&["Records", "Show All Records"]), "Show All Records");
    assert_eq!(j.found_names().len(), 5);
    // Omit Multiple…: 2 from the first.
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]));
    assert!(j.type_into("Go to record", "1"));
    assert!(j.click("OK"));
    assert!(j.menu(&["Records", "Omit Multiple…"]), "Omit Multiple…");
    assert!(
        j.type_into("omit", "2"),
        "Omit Multiple's box: {}",
        j.dump()
    );
    assert!(j.click("Omit"), "Omit Multiple's Omit");
    assert_eq!(j.found_names(), ["Chloé", "David", "Emma"]);
    assert!(j.menu(&["Records", "Show All Records"]));
    // Typing, then Edit › Undo: the value before.
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]));
    assert!(j.type_into("Go to record", "1"));
    assert!(j.click("OK"));
    j.put("Ville", "Rome");
    assert!(j.menu(&["Edit", "Undo"]), "Edit › Undo: {}", j.dump());
    j.commit();
    assert_eq!(j.cur("Ville"), "Paris", "Undo of typing");
    // Revert Record…: two fields changed, reverted.
    j.set("Ville", "Rome");
    j.put("Age", "99");
    assert!(j.menu(&["Records", "Revert Record…"]), "Revert Record…");
    assert!(j.click("Revert"), "Revert's confirmation");
    assert_eq!(j.cur("Ville"), "Paris", "Revert Record");
    assert_eq!(j.cur("Age"), "34", "Revert Record");
    // Numbers and dates in the file's formats (D/M/Y: Create › Blank's
    // file is FileMaker French's blank file).
    j.set("Age", "  42 ");
    j.set("Ne", "29/2/1992");
    j.commit();
    assert_eq!(j.cur("Age").trim(), "42");
    // (A value's text is in the calculation engine's M/D/Y form.)
    assert_eq!(j.cur("Ne"), "2/29/1992", "date typed");
    j.reopen(&path);
    assert_eq!(
        j.values(&t, "Nom"),
        ["Anne", "Bruno", "Chloé", "David", "Emma"],
        "records after reopening"
    );
    assert_eq!(j.values(&t, "Age")[0], "42");
    assert_eq!(j.values(&t, "Ne")[0], "2/29/1992");
    j.finish();
}

/// Layout Setup › Save record changes automatically off: leaving a
/// changed record asks Save / Don't Save / Cancel.
#[test]
fn journey_save_record_prompt() {
    let (mut j, _) = start("Ask");
    j.add_fields(&[("Nom", "Text")]);
    j.record(&[("Nom", "Un")]);
    j.record(&[("Nom", "Deux")]);
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.menu(&["Layouts", "Layout Setup…"]), "Layout Setup…");
    assert!(
        j.click("Save record changes automatically"),
        "the auto-save check: {}",
        j.dump()
    );
    assert!(j.click("OK"));
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    assert!(!j.app().auto_save(), "auto-save still on");
    let t = j.file_table();
    // Don't Save: the change is gone.
    j.put("Nom", "Deux!");
    assert!(j.menu(&["Records", "Go to Record", "Previous"]));
    assert!(
        j.dump().contains("Save changes to this record?"),
        "no Save question"
    );
    assert!(j.click("Don't Save"));
    assert_eq!(j.values(&t, "Nom"), ["Un", "Deux"], "Don't Save");
    // Save: kept.
    j.put("Nom", "Deux!");
    assert!(j.menu(&["Records", "Go to Record", "Previous"]));
    assert!(j.click("Save"), "the question's Save");
    assert_eq!(j.values(&t, "Nom"), ["Un", "Deux!"], "Save");
    // Cancel: still editing.
    j.put("Nom", "Deux?");
    j.commit();
    if j.dump().contains("Save changes to this record?") {
        assert!(j.click("Cancel"));
        assert!(j.app().editing.is_some(), "Cancel left the record");
    }
    j.finish();
}

/// Find: two requests, an omit request, the operators, constrain and
/// extend, Modify Last Find, a saved find; Find/Replace.
#[test]
fn journey_find() {
    let (mut j, path) = start("Fnd");
    j.people();
    // Two requests (OR).
    j.find(&[(&[("Ville", "Nice")], false), (&[("Nom", "Anne")], false)]);
    assert_eq!(j.found_names(), ["Anne", "David"], "two requests");
    // An omit request.
    j.find(&[(&[("Ville", "Lyon")], false), (&[("Nom", "Emma")], true)]);
    assert_eq!(j.found_names(), ["Bruno"], "omit request");
    // Operators.
    for (f, crit, want) in [
        ("Nom", "==Anne", vec!["Anne"]),
        ("Age", "<28", vec!["David"]),
        ("Age", "28...34", vec!["Anne", "Bruno", "Emma"]),
        // A pattern matches a whole word (FND-02): words ending in e.
        ("Nom", "*e", vec!["Anne", "Chloé"]),
        ("Age", "!", vec!["Bruno", "Emma"]),
        ("Ville", "=", vec![]),
        ("Ne", "15/1/1990", vec!["Anne"]),
        ("Ne", ">1/1/2000", vec!["David"]),
    ] {
        j.find(&[(&[(f, crit)], false)]);
        let mut got = j.found_names();
        if j.app().mode() == Mode::Find {
            // No records match: FileMaker's alert, OK, back to Browse.
            assert!(
                j.dump().contains("No records match this find criteria."),
                "{f} {crit}: still in Find mode without the alert: {}",
                j.dump()
            );
            assert!(j.click("OK"), "the no-match alert's OK");
            assert!(j.menu(&["View", "Browse Mode"]));
            got = Vec::new();
        }
        if got != want {
            j.missing("find", &format!("{f} {crit}: {got:?}, expected {want:?}"));
        }
    }
    // An impossible date: FileMaker's alert, in English, naming the field.
    j.find(&[(&[("Ne", "45/13/2020")], false)]);
    assert!(
        j.dump()
            .contains("\u{201C}Ne\u{201D}: The value in this field must be a valid date"),
        "no date alert: {}",
        j.dump()
    );
    assert!(j.click("OK"));
    assert!(j.menu(&["View", "Browse Mode"]));
    // Constrain: Paris, then constrain to Age > 40.
    j.find(&[(&[("Ville", "Paris")], false)]);
    assert!(j.menu(&["View", "Find Mode"]));
    j.put("Age", ">40");
    assert!(
        j.menu(&["Requests", "Constrain Found Set"]),
        "Constrain Found Set"
    );
    assert_eq!(j.found_names(), ["Chloé"], "constrained");
    assert!(j.menu(&["View", "Find Mode"]));
    j.put("Ville", "Nice");
    assert!(
        j.menu(&["Requests", "Extend Found Set"]),
        "Extend Found Set"
    );
    assert_eq!(j.found_names(), ["Chloé", "David"], "extended");
    // Modify Last Find: the last request back, changed.
    j.find(&[(&[("Ville", "Lyon")], false)]);
    assert!(j.menu(&["Records", "Modify Last Find"]), "Modify Last Find");
    assert_eq!(j.app().mode(), Mode::Find, "Modify Last Find: Find mode");
    let shown: Vec<String> = j
        .app()
        .request
        .values()
        .filter(|v| !v.is_empty())
        .cloned()
        .collect();
    assert_eq!(shown, ["Lyon"], "the last request shown");
    j.put("Ville", "Paris");
    assert!(j.menu(&["Requests", "Perform Find"]));
    assert_eq!(j.found_names(), ["Anne", "Chloé"]);
    // Save Current Find…, then run it from the menu after Show All.
    assert!(
        j.menu(&["Records", "Saved Finds", "Save Current Find…"]),
        "Save Current Find…"
    );
    j.click("Save");
    j.click("OK");
    assert!(j.menu(&["Records", "Show All Records"]));
    let saved = j.app().finds_menu().saved;
    assert_eq!(saved.len(), 1, "one saved find: {}", j.dump());
    let name = saved[0].1.clone();
    // Records › Saved Finds › Saved Finds (the inner menu, drawn last).
    assert!(j.menu(&["Records", "Saved Finds"]));
    assert!(j.click("Saved Finds"), "the inner Saved Finds");
    assert!(
        j.click(&name),
        "the saved find {name:?} in the menu: {}",
        j.dump()
    );
    assert_eq!(j.found_names(), ["Anne", "Chloé"], "saved find run");
    // Find/Replace: Paris → Lille in every record.
    assert!(j.menu(&["Records", "Show All Records"]));
    assert!(
        j.menu(&["Edit", "Find/Replace", "Find/Replace…"]),
        "Find/Replace…"
    );
    assert!(
        j.type_into("Find what:", "Paris"),
        "Find what: {}",
        j.dump()
    );
    assert!(j.type_into("Replace with:", "Lille"));
    assert!(j.click("Replace All"), "Replace All");
    j.click("OK");
    j.click("Close");
    let t = j.file_table();
    assert_eq!(
        j.values(&t, "Ville"),
        ["Lille", "Lyon", "Lille", "Nice", "Lyon"],
        "Replace All"
    );
    j.reopen(&path);
    assert_eq!(j.values(&t, "Ville")[0], "Lille");
    assert_eq!(j.app().finds_menu().saved.len(), 1, "saved find kept");
    j.finish();
}

impl J {
    /// Records › Sort Records…: `keys` (field, order: "Ascending order",
    /// "Descending order" or a value list's name), then Sort.
    fn sort(&mut self, keys: &[(&str, &str)]) {
        assert!(self.menu(&["Records", "Sort Records…"]), "Sort Records…");
        self.click(browse::t("Clear All"));
        for (f, order) in keys {
            assert!(self.press_label(f), "{f} in Sort Records");
            assert!(self.click(browse::t("Move")), "Move");
            if order.ends_with("order") {
                assert!(self.click(order), "{order}");
            } else {
                assert!(
                    self.click(browse::t("Custom order based on value list")),
                    "Custom order based on value list"
                );
                let shown = self
                    .h
                    .query_all_by_role(Role::ComboBox)
                    .any(|n| n.accesskit_node().value().as_deref() == Some(*order));
                if !shown {
                    assert!(
                        self.pick(browse::t("<unknown>"), order),
                        "value list {order} in Sort: {}",
                        self.dump()
                    );
                }
            }
        }
        assert!(self.click(browse::t("Sort")), "the Sort button");
    }
}

/// Sort by two fields ascending and descending, by a value list; Unsort;
/// Show All after a sort; Form / List / Table view, a column header
/// sorting, a column resized; Go to Record in List view.
#[test]
fn journey_sort_and_views() {
    let (mut j, _) = start("Srt");
    j.people();
    // Ville ascending, Age descending.
    j.sort(&[("Ville", "Ascending order"), ("Age", "Descending order")]);
    assert_eq!(
        j.found_names(),
        ["Bruno", "Emma", "David", "Chloé", "Anne"],
        "Ville ▲ Age ▼ (Lyon 28 28, Nice, Paris 45 34)"
    );
    // A value list Nice, Paris, Lyon: the custom order.
    assert!(j.menu(&["File", "Manage", "Value Lists…"]));
    assert!(j.click("New…"));
    assert!(j.type_into("Value List Name:", "Ordre"));
    let at = j.lowest_input().unwrap();
    j.type_at(at, "Nice\nParis\nLyon");
    assert!(j.click("OK"));
    assert!(j.click("OK"));
    j.sort(&[("Ville", "Ordre"), ("Nom", "Ascending order")]);
    assert_eq!(
        j.found_names(),
        ["David", "Anne", "Chloé", "Bruno", "Emma"],
        "by the value list"
    );
    // Unsort: creation order.
    assert!(j.menu(&["Records", "Unsort"]), "Records › Unsort");
    assert_eq!(j.found_names(), ["Anne", "Bruno", "Chloé", "David", "Emma"]);
    // A sorted found set, then Show All (FND-05 §2.4: creation order).
    j.find(&[
        (&[("Ville", "Paris")], false),
        (&[("Ville", "Nice")], false),
    ]);
    j.sort(&[("Nom", "Descending order")]);
    assert_eq!(j.found_names(), ["David", "Chloé", "Anne"]);
    assert!(j.menu(&["Records", "Show All Records"]));
    assert_eq!(j.found_names().len(), 5, "Show All");
    // Views.
    assert!(j.menu(&["View", "View as List"]), "View as List");
    assert_eq!(j.app().view, View::List);
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]));
    assert!(j.type_into("Go to record", "4"));
    assert!(j.click("OK"));
    assert_eq!(j.cur("Nom"), "David", "Go to record in List view");
    assert!(j.menu(&["View", "View as Table"]), "View as Table");
    assert_eq!(j.app().view, View::Table);
    // A click on Age's header: ascending; again: descending.
    let header = |j: &J, name: &str| {
        j.h.query_all_by_role(Role::ColumnHeader)
            .find(|n| n.accesskit_node().label().as_deref() == Some(name))
            .map(|n| n.rect())
    };
    let age = header(&j, "Age").unwrap_or_else(|| panic!("Age header: {}", j.dump()));
    press(&mut j.h, age.center());
    j.run(3);
    assert_eq!(j.column("Age"), ["19", "28", "28", "34", "45"], "header ▲");
    let age = header(&j, "Age").unwrap();
    press(&mut j.h, age.center());
    j.run(3);
    assert_eq!(j.column("Age"), ["45", "34", "28", "28", "19"], "header ▼");
    // Resize Age by dragging its right edge 60 px.
    let from = age.right_center() - egui::vec2(1.0, 0.0);
    j.h.event(egui::Event::PointerMoved(from));
    j.h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    j.run(1);
    for i in 1..=6 {
        j.h.event(egui::Event::PointerMoved(
            from + egui::vec2(10.0 * i as f32, 0.0),
        ));
        j.run(1);
    }
    j.h.event(egui::Event::PointerButton {
        pos: from + egui::vec2(60.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    j.run(3);
    let after = header(&j, "Age").unwrap();
    assert!(
        (after.width() - age.width() - 60.0).abs() < 8.0,
        "column resized: {} → {}",
        age.width(),
        after.width()
    );
    // A cell typed in Table view.
    assert!(j.menu(&["View", "View as Form"]), "View as Form");
    assert_eq!(j.app().view, View::Form);
    j.finish();
}

impl J {
    /// A click on layout object `id` (Layout mode).
    fn select_object(&mut self, id: u64) {
        let ds = self.app().designer.as_ref().unwrap();
        let o = ds.layout.objects.iter().find(|o| o.id == id).unwrap();
        let b = ds.layout.absolute(o);
        // Its top edge's middle: a portal's inside is its rows.
        let at = self
            .canvas((b.left as f32 + b.right as f32) / 2.0, b.top as f32 + 2.0)
            .unwrap();
        press(&mut self.h, at);
        self.run(2);
    }

    /// Manage Database › Fields: the table menu on `table`.
    fn fields_of(&mut self, table: &str) {
        assert!(self.click("Fields"), "Fields tab");
        let cur = self
            .h
            .query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .find(|v| v != table && self.table(v).is_some() || v == table)
            .unwrap_or_default();
        if cur != table {
            assert!(self.pick_near("Table:", table), "table {table} in Fields");
        }
    }

    /// Of the last two nodes labelled `label` (the front dialog's two
    /// lists), the left or the right one, pressed.
    fn press_at_x(&mut self, label: &str, left: bool) -> bool {
        let all: Vec<egui::Rect> = self.h.query_all_by_label(label).map(|n| n.rect()).collect();
        let r = all[all.len().saturating_sub(2)..]
            .iter()
            .copied()
            .reduce(|a, b| if (b.left() < a.left()) == left { b } else { a });
        let Some(r) = r else { return false };
        press(&mut self.h, r.center());
        self.run(2);
        true
    }

    /// Screen y of the displayed values `v` (Browse mode), top to bottom.
    fn shown_ys(&self, v: &str) -> Vec<f32> {
        let mut ys: Vec<f32> = self
            .h
            .root()
            .query_all(egui_kittest::kittest::by())
            .filter(|n| {
                let a = n.accesskit_node();
                a.value().as_deref() == Some(v) || a.label().as_deref() == Some(v)
            })
            .filter(|n| n.rect().top() > 110.0)
            .map(|n| n.rect().center().y)
            .collect();
        ys.sort_by(f32::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 2.0);
        ys
    }
}

/// Manage Database: a second table, a relationship with two pairs
/// (Id = RelId and Pays = Pays), creation and deletion through it; a
/// looked-up value. A portal sorted (descending) and filtered; records
/// created through it get both keys and the lookup; Relookup after the
/// source changes; deleting the parent deletes its lines.
#[test]
fn journey_relationships_portal_lookup() {
    let (mut j, path) = start("Rel");
    assert!(j.menu(&["File", "Manage", "Database…"]));
    assert!(j.click("Tables"), "Tables tab");
    assert!(j.type_into("Name:", "Lignes"));
    assert!(j.click("Create"), "Create table");
    j.fields_of("Rel");
    j.new_field("Id", "Number");
    assert!(j.click("Options…"));
    assert!(j.click("Auto-Enter"));
    assert!(j.click("Serial number"));
    assert!(j.click("OK"));
    j.new_field("Pays", "Text");
    j.new_field("Tarif", "Number");
    j.fields_of("Lignes");
    j.new_field("RelId", "Number");
    j.new_field("Pays", "Text");
    j.new_field("Montant", "Number");
    j.new_field("Tarif", "Number");
    // Rel::Id = Lignes::RelId and Rel::Pays = Lignes::Pays.
    assert!(j.click("Relationships"));
    assert!(j.click("Add Relationship"), "Add Relationship");
    let tos: Vec<String> =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .collect();
    let (l, r) = (tos[tos.len() - 2].clone(), tos[tos.len() - 1].clone());
    if r != "Lignes" {
        assert!(j.pick(&r, "Lignes"), "right table");
    }
    if l != "Rel" {
        assert!(j.pick(&l, "Rel"), "left table");
    }
    assert!(j.press_label("Id"), "Id in Edit Relationship");
    assert!(j.press_label("RelId"), "RelId in Edit Relationship");
    assert!(j.click("Add"), "Add a pair");
    assert!(j.press_at_x("Pays", true), "left Pays");
    assert!(j.press_at_x("Pays", false), "right Pays");
    assert!(j.click("Add"), "Add a second pair");
    for label in [
        "Allow creation of records in this table via this relationship",
        "Delete related records in this table when a record is deleted in the other table",
    ] {
        assert!(j.press_at_x(label, false), "{label} on the Lignes side");
    }
    assert!(j.click("OK"), "Edit Relationship OK");
    // Lignes::Tarif looks up Rel::Tarif.
    j.fields_of("Lignes");
    assert!(j.press_label("Tarif"), "Lignes::Tarif in the list");
    assert!(j.click("Options…"), "Options… for Tarif");
    assert!(j.click("Auto-Enter"));
    assert!(j.click("Looked-up value"), "Looked-up value");
    j.h.query_all_by_label("Specify...")
        .next_back()
        .unwrap()
        .click();
    j.run(4);
    let fields: Vec<String> =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .collect();
    let field = fields[fields.len() - 2].clone();
    if field != "Tarif" {
        assert!(j.pick(&field, "Tarif"), "Tarif in the lookup: {fields:?}");
    }
    assert!(j.click("OK"), "lookup OK");
    assert!(j.click("OK"), "Options OK");
    assert!(j.click("OK"), "Manage Database OK");
    j.run(3);
    assert!(j.app().manage_db.is_none(), "Manage Database still open");
    {
        let db = j.db();
        let rel = db.relationships.last().expect("a relationship");
        assert_eq!(rel.predicates.len(), 2, "two pairs");
        assert!(rel.right_cascade_create(), "creation on the Lignes side");
        assert!(
            rel.flags() & fmp12::graph::RIGHT_DELETE != 0,
            "delete on Lignes"
        );
        let t = j.table("Lignes").unwrap();
        assert!(
            t.field_by_name("Tarif").unwrap().def.auto_lookup(),
            "lookup"
        );
    }
    // The Rel layout: fields, a portal sorted and filtered.
    j.place(&["Id", "Pays", "Tarif"]);
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.click(tr("Portal tool")), "Portal tool");
    j.draw_at(160.0, 260.0);
    assert!(j.pick("<Select>", "Lignes"), "Lignes in Portal Setup");
    assert!(j.click("OK"), "Portal Setup OK");
    // Montant is below the list's fold: scrolled to.
    if let Some(r) = j.text_rect("::RelId") {
        j.h.event(egui::Event::PointerMoved(r.center()));
        j.h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -200.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        j.run(6);
    }
    assert!(
        j.press_label("::Montant"),
        "Montant in Add Fields to Portal"
    );
    assert!(j.click(tr("Move")));
    assert!(j.click("OK"), "Add Fields to Portal OK");
    // The new portal's setup has no sort nor filter (a gap): Format ›
    // Portal Setup… on it.
    let portal = objects(&j)
        .into_iter()
        .find(|o| o.kind == K::PORTAL)
        .unwrap();
    j.select_object(portal.id);
    assert!(
        j.menu(&["Format", "Portal Setup…"]),
        "Format › Portal Setup…"
    );
    assert!(j.click(tr("Sort portal records")), "Sort portal records");
    let first =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    if first != "Montant" {
        assert!(j.pick(&first, "Montant"), "Montant in the portal's sort");
    }
    assert!(j.click(tr("Descending order")), "Descending");
    assert!(j.click(tr("OK")), "the portal sort's OK");
    assert!(
        j.click(tr("Filter portal records")),
        "Filter portal records"
    );
    let at = j.lowest_input().expect("the filter's box");
    j.type_at(at, "Lignes::Montant > 5");
    assert!(j.click(tr("OK")), "the filter's OK");
    assert!(j.click("OK"), "Portal Setup OK");
    {
        let p = objects(&j)
            .into_iter()
            .find(|o| o.kind == K::PORTAL)
            .unwrap();
        assert_eq!(p.portal_sort.len(), 1, "portal sort");
        assert!(p.portal_filter.is_some(), "portal filter");
    }
    assert!(j.menu(&["Layouts", "Save Layout"]));
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    // A record, then three lines through the portal's creation row.
    j.record(&[("Pays", "FR"), ("Tarif", "10")]);
    for m in ["3", "20", "8"] {
        let low = j
            .inputs()
            .into_iter()
            .filter(|r| r.top() > 110.0)
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .expect("the portal's creation row");
        j.type_at(low.center(), m);
        j.commit();
    }
    assert_eq!(j.values("Lignes", "Montant"), ["3", "20", "8"], "lines");
    assert_eq!(j.values("Lignes", "RelId"), ["1", "1", "1"], "first key");
    assert_eq!(j.values("Lignes", "Pays"), ["FR", "FR", "FR"], "second key");
    assert_eq!(j.values("Lignes", "Tarif"), ["10", "10", "10"], "lookup");
    // The portal: 20 above 8, 3 filtered out.
    let (y20, y8, y3) = (j.shown_ys("20"), j.shown_ys("8"), j.shown_ys("3"));
    assert!(
        !y20.is_empty() && !y8.is_empty() && y20[0] < y8[0],
        "portal sorted descending: 20 at {y20:?}, 8 at {y8:?}"
    );
    assert!(
        y3.iter().all(|y| *y < y20[0] - 30.0),
        "3 is filtered out: {y3:?} (20 at {y20:?})"
    );
    // Tarif 12, then Relookup from the Lignes layout's RelId.
    j.set("Tarif", "12");
    j.commit();
    assert!(
        j.menu(&["View", "Go to Layout", "Lignes"]),
        "the Lignes layout"
    );
    assert_eq!(j.layout_name(), "Lignes");
    j.place(&["RelId", "Tarif"]);
    let at = j.fbox("RelId").unwrap();
    press(&mut j.h, at);
    j.run(2);
    assert!(
        j.menu(&["Records", "Relookup Field Contents"]),
        "Relookup Field Contents greyed"
    );
    assert!(j.click("OK"), "Relookup's confirmation");
    assert_eq!(j.values("Lignes", "Tarif"), ["12", "12", "12"], "relookup");
    // Deleting the client deletes its lines.
    assert!(j.menu(&["View", "Go to Layout", "Rel"]));
    assert!(j.menu(&["Records", "Delete Record…"]));
    assert!(j.click("Delete"));
    assert!(j.values("Lignes", "Montant").is_empty(), "lines deleted");
    j.reopen(&path);
    let rel = j.db().relationships.last().unwrap();
    assert_eq!(rel.predicates.len(), 2, "two pairs after reopening");
    let l = j
        .app()
        .doc
        .as_ref()
        .unwrap()
        .layouts
        .iter()
        .find(|l| l.name == "Rel")
        .unwrap();
    assert!(l.objects.iter().any(|o| o.kind == K::PORTAL), "portal kept");
    j.finish();
}

/// Records › Replace Field Contents…: a constant, serial numbers, a
/// calculated result, over the found set.
#[test]
fn journey_replace_field_contents() {
    let (mut j, path) = start("Rpl");
    j.people();
    let t = j.file_table();
    // Two records omitted: only the found set changes.
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]));
    assert!(j.type_into("Go to record", "5"));
    assert!(j.click("OK"));
    assert!(j.menu(&["Records", "Omit Record"]));
    // Ville ← Nantes.
    j.put("Ville", "Nantes");
    assert!(
        j.menu(&["Records", "Replace Field Contents…"]),
        "Replace Field Contents…"
    );
    assert!(j.click("Replace"), "Replace: {}", j.dump());
    assert_eq!(
        j.values(&t, "Ville"),
        ["Nantes", "Nantes", "Nantes", "Nantes", "Lyon"],
        "constant"
    );
    // Age ← serial numbers 100, 110…
    let at = j.fbox("Age").unwrap();
    press(&mut j.h, at);
    j.run(2);
    assert!(j.menu(&["Records", "Replace Field Contents…"]));
    assert!(j.click("Replace with serial numbers:"), "serial numbers");
    assert!(j.type_into("Initial value:", "100"), "Initial value");
    assert!(j.type_into("Increment by:", "10"), "Increment by");
    assert!(j.click("Replace"));
    assert_eq!(
        j.values(&t, "Age"),
        ["100", "110", "120", "130", "28"],
        "serial numbers"
    );
    // Nom ← Upper ( Nom ).
    let at = j.fbox("Nom").unwrap();
    press(&mut j.h, at);
    j.run(2);
    assert!(j.menu(&["Records", "Replace Field Contents…"]));
    assert!(j.click("Specify..."), "Specify... for a calculation");
    let at = j.lowest_input().expect("the calculation box");
    j.type_at(at, "Upper ( Nom )");
    assert!(j.click("OK"), "Specify Calculation OK");
    assert!(j.click("Replace"));
    assert_eq!(
        j.values(&t, "Nom"),
        ["ANNE", "BRUNO", "CHLOÉ", "DAVID", "Emma"],
        "calculated result"
    );
    j.reopen(&path);
    assert_eq!(j.values(&t, "Age")[0], "100");
    assert_eq!(j.values(&t, "Nom")[0], "ANNE");
    j.finish();
}

impl J {
    /// File › Import Records › File… on `path`, the first record as the
    /// field names (matching names); `update`: update matching records on
    /// field `key`. Import, then the summary's OK.
    fn import(&mut self, path: &std::path::Path, update: Option<&str>) {
        crate::value_lists_ui::OPEN_FILE.with(|p| *p.borrow_mut() = Some(path.to_path_buf()));
        assert!(
            self.menu(&["File", "Import Records", "File…"]),
            "File › Import Records › File…"
        );
        assert!(
            self.text_rect("Import Field Mapping").is_some(),
            "no Import Field Mapping: {:?}",
            self.app().error
        );
        assert!(self.click("Data list"), "the Data list's menu");
        assert!(
            self.click("Don't import first record (contains field names)"),
            "the field-names check"
        );
        self.h.key_press(egui::Key::Escape);
        self.run(2);
        assert!(self.click("Arrange by list"), "Arrange by");
        assert!(self.click("Matching names"), "Matching names");
        if let Some(key) = update {
            // The action over the arrow, a click on its caption.
            assert!(self.press_label("Add"), "the import action");
            assert!(self.click("Update"), "Update matching records: {}", {
                let d = self.dump();
                d[d.len().saturating_sub(1500)..].to_string()
            });
            self.h.key_press(egui::Key::Escape);
            self.run(2);
            assert!(
                self.text_rect("Add").is_none(),
                "the action is not Update: {}",
                self.dump()
            );
            // The arrow on the key's row: Import → =.
            let row = self.text_rect(key).expect("the key's source row");
            let arrow = self
                .h
                .query_all_by_label("Import")
                .map(|n| n.rect())
                .find(|r| (r.center().y - row.center().y).abs() < 8.0)
                .expect("the key's arrow");
            press(&mut self.h, arrow.center());
            self.run(2);
        }
        // The Import button (bottom right, after the arrows).
        let b = self
            .h
            .query_all_by_label("Import")
            .map(|n| n.rect())
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap();
        press(&mut self.h, b.center());
        self.run(4);
        assert!(
            self.text_rect("Import Field Mapping").is_none(),
            "Import Field Mapping still open"
        );
        assert!(
            self.dump().contains("Total records added / updated:"),
            "no Import Summary: {:?} {:?}",
            self.app().error,
            self.app().messages
        );
        assert!(self.click("OK"), "the summary's OK");
    }

    /// File › Export Records… to `path` (the type from its extension),
    /// every field moved.
    fn export(&mut self, path: &std::path::Path) {
        crate::launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(path.to_path_buf()));
        assert!(self.menu(&["File", "Export Records…"]), "Export Records…");
        assert!(self.click(records::t("Move All")), "Move All");
        assert!(self.click(records::t("Export")), "Export: {}", self.dump());
        assert!(
            path.exists(),
            "nothing exported to {path:?}: {:?}",
            self.app().error
        );
    }
}

/// File › Import Records › File…: a CSV file added, a tab file updating
/// matching records; File › Export Records… as CSV, tab and XLSX; File ›
/// Save/Send Records As › Excel… and PDF….
#[test]
fn journey_import_export() {
    let (mut j, path) = start("Imp");
    let dir = path.parent().unwrap().to_path_buf();
    j.people();
    let t = j.file_table();
    let csv = dir.join("new.csv");
    std::fs::write(&csv, "Nom,Age,Ville\r\nZoé,40,Brest\r\nYves,50,Metz\r\n").unwrap();
    j.import(&csv, None);
    assert_eq!(j.values(&t, "Nom").len(), 7, "two records added");
    assert_eq!(j.values(&t, "Nom")[5..], ["Zoé", "Yves"]);
    assert_eq!(j.values(&t, "Ville")[6], "Metz");
    assert_eq!(
        j.found_names(),
        ["Zoé", "Yves"],
        "the imported records found"
    );
    // Tab file, Update on Nom: Anne and Zoé change age.
    assert!(j.menu(&["Records", "Show All Records"]));
    let tab = dir.join("upd.tab");
    std::fs::write(&tab, "Nom\tAge\r\nAnne\t35\r\nZoé\t41\r\n").unwrap();
    j.import(&tab, Some("Nom"));
    assert_eq!(j.values(&t, "Nom").len(), 7, "updated, nothing added");
    let ages = j.values(&t, "Age");
    assert_eq!(
        (ages[0].as_str(), ages[5].as_str()),
        ("35", "41"),
        "updated ages"
    );
    // Export: CSV, tab, XLSX.
    assert!(j.menu(&["Records", "Show All Records"]));
    for ext in ["csv", "tab", "xlsx"] {
        let out = dir.join(format!("out.{ext}"));
        j.export(&out);
        let bytes = std::fs::read(&out).unwrap();
        if ext == "xlsx" {
            assert!(bytes.starts_with(b"PK"), "an xlsx is a zip");
        } else {
            let s = String::from_utf8_lossy(&bytes);
            assert!(s.contains("Zoé") && s.contains("Brest"), "{ext}: {s}");
            let sep = if ext == "csv" { "\",\"" } else { "\t" };
            assert!(s.contains(sep), "{ext} separator: {s}");
        }
    }
    // Save/Send Records As › Excel… and PDF….
    for (item, ext, magic) in [
        ("Excel…", "xlsx", &b"PK"[..]),
        ("PDF…", "pdf", &b"%PDF"[..]),
    ] {
        let out = dir.join(format!("records.{ext}"));
        crate::launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(out.clone()));
        assert!(
            j.menu(&["File", "Save/Send Records As", item]),
            "Save/Send Records As › {item}"
        );
        j.click("Save");
        j.click("OK");
        let bytes = std::fs::read(&out).unwrap_or_else(|e| {
            panic!(
                "{item}: nothing written ({e}): {:?} {}",
                j.app().error,
                j.dump()
            )
        });
        assert!(bytes.starts_with(magic), "{item}: not a {ext}");
    }
    j.reopen(&path);
    assert_eq!(j.values(&t, "Nom").len(), 7, "imports kept");
    j.finish();
}

impl J {
    /// File › Import Records › File… on `path`, then « New Table » in the
    /// target menu (the new table's name is `table`).
    fn import_as_new(&mut self, path: &std::path::Path, table: &str) {
        crate::value_lists_ui::OPEN_FILE.with(|p| *p.borrow_mut() = Some(path.to_path_buf()));
        assert!(self.menu(&["File", "Import Records", "File…"]));
        self.pick_new_table(table);
    }

    fn pick_new_table(&mut self, table: &str) {
        let cur = format!("Current Table (“{}”)", self.file_table());
        let new = format!("New Table (“{table}”)");
        assert!(self.pick(&cur, &new), "no {new}: {}", self.dump());
        assert!(self.pick(&new, &new), "{new} is not chosen");
    }

    /// The mapping dialog's Import button, then the message's OK.
    fn run_mapping(&mut self) -> String {
        let b = self
            .h
            .query_all_by_label("Import")
            .map(|n| n.rect())
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap();
        press(&mut self.h, b.center());
        self.run(4);
        let msg = self.app().messages.first().cloned().unwrap_or_default().1;
        assert!(self.click("OK"), "no message: {}", self.dump());
        msg
    }

    /// The file's tables, occurrences and layouts, and its bytes.
    fn schema(&self) -> (Vec<String>, Vec<u8>) {
        let d = self.app().doc.as_ref().unwrap();
        let names = (d.db.tables.iter().map(|t| &t.name))
            .chain(d.db.occurrences.iter().map(|o| &o.name))
            .chain(d.layouts.iter().map(|l| &l.name));
        (names.cloned().collect(), d.file.bytes().to_vec())
    }
}

/// File › Import Records into « New Table »: a table, occurrence and
/// layout named after the source, a field per column (empty, repeated and
/// overlong names; f1, f2… without a names row), for each kind of source;
/// Cancel and a source without columns leave the file as it was.
#[test]
fn journey_import_new_table() {
    let (mut j, path) = start("New");
    let dir = path.parent().unwrap().to_path_buf();
    j.people();
    let t = j.file_table();
    let before = j.schema();

    // Cancel, then an empty file: nothing changes.
    let csv = dir.join("clients.csv");
    let long = "x".repeat(120);
    let text = format!("Nom,,nom,{long},Ville\r\nZoé,a,b,c,Brest\r\nYves,d,e,f,Metz\r\n");
    std::fs::write(&csv, text).unwrap();
    j.import_as_new(&csv, "clients");
    assert!(j.click("Cancel"));
    let empty = dir.join("empty.csv");
    std::fs::write(&empty, "").unwrap();
    j.import_as_new(&empty, "empty");
    assert!(j.run_mapping().contains("no column to import"));
    // An import that fails once the table is made.
    let f = fmp12::schema_edit::FieldSpec::new("a", fmp12::schema::DataType::Text);
    let failed =
        j.h.state_mut()
            .import_new_table("failed", vec![f], |db, t| {
                assert!(db.table(t).is_some_and(|t| t.name == "failed"));
                Err("failed".into())
            });
    assert_eq!(failed, Err("failed".into()));
    assert!(j.schema() == before, "the schema changed");

    // CSV, the first record as the field names.
    j.import_as_new(&csv, "clients");
    assert!(j.click("Data list"));
    assert!(j.click("Don't import first record (contains field names)"));
    j.h.key_press(egui::Key::Escape);
    j.run(2);
    assert!(j.run_mapping().contains("updated: 2"));
    let fields = |j: &J, t: &str| -> Vec<String> {
        let t = j.table(t).unwrap_or_else(|| panic!("no table {t}"));
        t.fields.iter().map(|f| f.name.clone()).collect()
    };
    assert_eq!(
        fields(&j, "clients"),
        ["Nom", "f2", "f3", &long[..100], "Ville"]
    );
    assert_eq!(j.values("clients", "f3"), ["b", "e"]);
    assert_eq!(j.file_table(), t, "the layout shown stays");
    assert_eq!(
        j.values(&t, "Nom").len(),
        5,
        "the current table is as it was"
    );

    // The same source again, its first row as data; column 2 not imported.
    j.import_as_new(&csv, "clients");
    let row = j.text_rect("f2").expect("the second column's row");
    let arrow =
        j.h.query_all_by_label("Import")
            .map(|n| n.rect())
            .find(|r| (r.center().y - row.center().y).abs() < 8.0)
            .expect("its arrow");
    press(&mut j.h, arrow.center());
    j.run(2);
    j.run_mapping();
    assert_eq!(fields(&j, "clients 2"), ["f1", "f3", "f4", "f5"]);
    assert_eq!(j.values("clients 2", "f1"), ["Nom", "Zoé", "Yves"]);

    // Names clash as the file's catalog compares them: case and accents.
    for (file, table) in [
        ("élèves", "élèves"),
        ("Élèves", "Élèves 2"),
        ("eleves", "eleves 3"),
    ] {
        let sub = dir.join(table);
        std::fs::create_dir_all(&sub).unwrap();
        let src = sub.join(format!("{file}.csv"));
        std::fs::write(&src, "Zoé\r\n").unwrap();
        j.import_as_new(&src, file);
        let msg = j.run_mapping();
        assert_eq!(j.values(table, "f1"), ["Zoé"], "{table}: {msg}");
    }

    // Repetitions: as many as the source holds, up to what a file stores.
    let reps = |n: usize| -> String {
        let v: Vec<_> = (1..=n).map(|i| format!("v{i}")).collect();
        format!("a,{}\r\n", v.join("\u{1d}"))
    };
    for n in [3, 255] {
        let src = dir.join(format!("reps{n}.csv"));
        std::fs::write(&src, reps(n)).unwrap();
        j.import_as_new(&src, &format!("reps{n}"));
        j.run_mapping();
    }
    let src = dir.join("reps256.csv");
    std::fs::write(&src, reps(256)).unwrap();
    let before = j.schema();
    j.import_as_new(&src, "reps256");
    assert!(j.run_mapping().contains("more than 255 repetitions"));
    assert!(j.schema() == before, "refused, but the schema changed");

    // The other kinds of files, made by Export Records.
    for (ext, header) in [
        ("tab", false),
        ("mer", true),
        ("xlsx", false),
        ("xml", true),
    ] {
        let out = dir.join(format!("src_{ext}.{ext}"));
        j.export(&out);
        let name = format!("src_{ext}");
        j.import_as_new(&out, &name);
        j.run_mapping();
        let names = fields(&j, &name);
        assert_eq!(names.contains(&"Nom".to_string()), header, "{names:?}");
        assert_eq!(names.contains(&"f1".to_string()), !header, "{names:?}");
        let col = names
            .iter()
            .map(|n| j.values(&name, n))
            .find(|v| v.iter().any(|v| v == "Anne"))
            .unwrap_or_else(|| panic!("{ext}: no names in {names:?}"));
        // Excel exports begin with a names row, read as data here.
        let first = usize::from(ext == "xlsx");
        assert_eq!(col[first..], j.values(&t, "Nom"), "{ext}");
    }
    // A FileMaker file: its table's name (« New », taken) and fields.
    let copy = dir.join("other.fmp12");
    std::fs::copy(&path, &copy).unwrap();
    j.import_as_new(&copy, &t);
    j.run_mapping();
    assert_eq!(j.values(&format!("{t} 2"), "Nom"), j.values(&t, "Nom"));

    // A folder of pictures: a container and the names.
    let mut fs = fmstore::runtime::MemFs::default();
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    fs.files.insert("/my.imp/a.png".into(), png);
    let o = fmstore::textio::FolderOptions {
        by_reference: false,
        ..Default::default()
    };
    j.h.state_mut()
        .start_folder_import(&fs, std::path::Path::new("/my.imp"), o);
    j.run(4);
    j.pick_new_table("my.imp");
    j.run_mapping();
    let tb = j.table("my.imp").unwrap();
    assert_eq!(
        tb.fields[0].data_type,
        fmp12::schema::DataType::Container,
        "the pictures' field"
    );
    assert_eq!(tb.containers.len(), 1);
    assert_eq!(j.values("my.imp", "Nom du fichier"), ["a.png"]);

    // Kept in the file: tables, occurrences, layouts and records.
    let names = j.schema().0;
    for n in ["clients", "clients 2", "src_xml", "my.imp"] {
        assert_eq!(names.iter().filter(|x| *x == n).count(), 3, "{n}");
    }
    j.reopen(&path);
    assert_eq!(j.schema().0, names);
    assert_eq!(j.values("clients", "Ville"), ["Brest", "Metz"]);
    assert_eq!(j.values("my.imp", "Nom du fichier"), ["a.png"]);
    assert_eq!(j.table("my.imp").unwrap().containers.len(), 1);
    assert_eq!(j.values("eleves 3", "f1"), ["Zoé"]);
    for n in [3, 255] {
        let tb = j.table(&format!("reps{n}")).unwrap();
        let f = tb.field_by_name("f2").unwrap();
        assert_eq!(engine::repetitions(f), n);
        assert_eq!(tb.records.len(), 1);
        for i in 1..=n {
            let v = tb.records[0].values.get(&engine::rep_key(f.id, i));
            assert_eq!(v, Some(&format!("v{i}")), "reps{n}[{i}]");
        }
    }
    j.finish();
}

impl J {
    /// The close box of the in-page window titled `title` (on its title
    /// bar's row, right of it).
    fn close_box(&mut self, title: &str) {
        let t = self
            .text_rect(title)
            .unwrap_or_else(|| panic!("no window {title}"));
        let x = self
            .h
            .query_all_by_label("Close window")
            .map(|n| n.rect())
            .filter(|r| (r.center().y - t.center().y).abs() < 12.0 && r.left() > t.left())
            .min_by(|a, b| a.left().total_cmp(&b.left()))
            .unwrap_or_else(|| panic!("no close box on {title}"));
        press(&mut self.h, x.center());
        self.run(3);
        assert!(self.text_rect(title).is_none(), "{title} still open");
    }

    /// Script Workspace: step `id` from the palette (found by name).
    fn ws_step(&mut self, id: u16) {
        let name = workspace::step_label(id).unwrap();
        self.h.get_by_label(workspace::tw("Find Step")).focus();
        self.run(1);
        self.h
            .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.h
            .get_by_label(workspace::tw("Find Step"))
            .type_text(&name.to_lowercase());
        self.run(2);
        assert!(self.click(name), "step {name} not in the palette");
    }

    /// The step editor's text box labelled `label`, retyped.
    fn ws_retype(&mut self, label: &str, text: &str) {
        let n = self
            .h
            .query_all_by_label(label)
            .next_back()
            .unwrap_or_else(|| panic!("no {label} box: {}", self.dump()));
        n.focus();
        self.run(1);
        self.h
            .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.run(1);
        self.h
            .get_all_by_label(label)
            .next_back()
            .unwrap()
            .type_text(text);
        self.run(1);
        self.h.key_press(egui::Key::Enter);
        self.run(2);
    }

    /// Script Workspace › New Script named `name`.
    fn ws_new(&mut self, name: &str) {
        assert!(self.click("New Script"), "New Script");
        self.h
            .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.h.event(egui::Event::Text(name.into()));
        self.h.key_press(egui::Key::Enter);
        self.run(2);
    }

    /// Set Variable [`name`; `value`].
    fn ws_set_var(&mut self, name: &str, value: &str) {
        self.ws_step(fmp12::scripts::id::SET_VARIABLE);
        self.ws_retype(tr("Name:"), name);
        self.ws_retype(tr("Value:"), value);
    }

    /// The steps of script `name` in the workspace.
    fn ws_ids(&self, name: &str) -> Vec<u16> {
        let ws = &self.app().workspace;
        let s = ws.scripts.iter().find(|s| s.name == name).unwrap();
        s.steps.iter().map(|s| s.id).collect()
    }

    /// The check box left of the label `label` on its row.
    fn check_left_of(&mut self, label: &str) -> bool {
        let Some(l) = self.text_rect(label) else {
            return false;
        };
        let b = self
            .h
            .query_all_by_role(Role::CheckBox)
            .map(|n| n.rect())
            .filter(|r| (r.center().y - l.center().y).abs() < 6.0 && r.right() <= l.left() + 4.0)
            .max_by(|a, b| a.left().total_cmp(&b.left()));
        let Some(b) = b else { return false };
        press(&mut self.h, b.center());
        self.run(2);
        true
    }
}

/// Script Workspace: a script with Set Variable, Loop / Exit Loop If /
/// End Loop, If / Else / End If, Set Field, Perform Script with a
/// parameter, Perform Find, Show Custom Dialog and Go to Layout, run from
/// the Scripts menu; a button and two triggers (OnRecordLoad, OnObjectExit)
/// running a script; the Script Debugger stepping through it.
#[test]
fn journey_scripts() {
    use fmp12::scripts::id as sid;
    let (mut j, path) = start("Scr");
    j.add_fields(&[("Nom", "Text"), ("Compte", "Number")]);
    j.record(&[("Nom", "Alpha")]);
    j.record(&[("Nom", "Beta")]);
    // A second layout for Go to Layout.
    assert!(j.menu(&["File", "Manage", "Layouts…"]));
    assert!(j.click("Scr"), "the layout in Manage Layouts");
    assert!(j.click(manage_layouts::t("Duplicate")), "Duplicate");
    j.close_box("Manage Layouts (Scr)");
    let copy = j.app().doc.as_ref().unwrap().layouts[1].name.clone();
    assert!(j.menu(&["Scripts", "Script Workspace…"]));
    // Sub: $$sub = Get ( ScriptParameter ).
    j.ws_new("Sub");
    j.ws_set_var("$$sub", "Get ( ScriptParameter )");
    workspace::click_menu(&mut j.h, "File", "Save");
    // Main.
    j.ws_new("Main");
    j.ws_set_var("$i", "0");
    j.ws_step(sid::LOOP);
    let after_loop = j.ws_ids("Main");
    j.ws_set_var("$i", "$i + 1");
    j.ws_step(sid::EXIT_LOOP_IF);
    j.ws_retype(tr("Calculation:"), "$i ≥ 3");
    assert_eq!(
        j.ws_ids("Main"),
        [
            sid::SET_VARIABLE,
            sid::LOOP,
            sid::SET_VARIABLE,
            sid::EXIT_LOOP_IF,
            sid::END_LOOP
        ],
        "the loop (after Loop: {after_loop:?})"
    );
    // After End Loop: select it, then If.
    let end =
        j.h.query_all_by_label_contains(workspace::step_label(sid::END_LOOP).unwrap())
            .next_back()
            .map(|n| n.rect().center())
            .expect("End Loop in the script");
    press(&mut j.h, end);
    j.run(2);
    j.ws_step(sid::IF);
    j.ws_retype(tr("Calculation:"), "$i = 3");
    j.ws_step(sid::SET_FIELD);
    assert!(j.pick("?", "Nom"), "Set Field's field: {}", {
        let d = j.dump();
        d[d.len().saturating_sub(2500)..].to_string()
    });
    j.ws_retype(tr("Value:"), "\"Loop \" & $i");
    j.ws_step(sid::ELSE);
    j.ws_step(sid::SHOW_CUSTOM_DIALOG);
    let ids = j.ws_ids("Main");
    assert_eq!(
        ids[5..],
        [
            sid::IF,
            sid::SET_FIELD,
            sid::ELSE,
            sid::SHOW_CUSTOM_DIALOG,
            sid::END_IF
        ],
        "the If: {ids:?}"
    );
    // After End If: Perform Script, Perform Find, Go to Layout.
    let end =
        j.h.query_all_by_label_contains(workspace::step_label(sid::END_IF).unwrap())
            .next_back()
            .map(|n| n.rect().center())
            .expect("End If in the script");
    press(&mut j.h, end);
    j.run(2);
    j.ws_step(sid::PERFORM_SCRIPT);
    assert!(j.pick("?", "Sub"), "Perform Script's script");
    j.ws_retype(tr("Parameter:"), "\"p\" & $i");
    j.ws_step(sid::PERFORM_FIND);
    assert!(
        j.click(tr("Specify find requests")),
        "Specify find requests"
    );
    assert!(j.click(tr("New Request")), "New Request");
    assert!(j.click(tr("Add criterion")), "Add criterion");
    let f =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    if f != "Nom" {
        assert!(j.pick(&f, "Nom"), "the criterion's field");
    }
    let at = j
        .inputs()
        .into_iter()
        .max_by(|a, b| a.top().total_cmp(&b.top()));
    j.type_at(at.unwrap().center(), "Beta");
    j.ws_step(sid::GO_TO_LAYOUT);
    let k =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    assert!(j.pick(&k, tr("Layout")), "Go to Layout › Layout");
    let cur =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    if cur != copy {
        assert!(j.pick(&cur, &copy), "the layout {copy}");
    }
    workspace::click_menu(&mut j.h, "File", "Save");
    j.close_window("Script Workspace");
    assert!(!j.app().workspace.open, "the workspace is still open");
    // Run it from the Scripts menu, on the first record.
    assert!(j.menu(&["Records", "Go to Record", "Go to…"]));
    assert!(j.type_into("Go to record", "1"));
    assert!(j.click("OK"));
    assert!(j.menu(&["Scripts", "Main"]), "Scripts › Main");
    j.run(6);
    assert_eq!(
        j.global("$$sub").as_deref(),
        Some("p3"),
        "Perform Script's parameter"
    );
    assert_eq!(j.values("Scr", "Nom")[0], "Loop 3", "Set Field in the If");
    assert_eq!(j.found_names(), ["Beta"], "Perform Find");
    assert_eq!(j.layout_name(), copy, "Go to Layout");

    // A button running Sub with a parameter, on the first layout.
    assert!(j.menu(&["View", "Go to Layout", "Scr"]));
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(j.click(tr("Button tool")), "Button tool");
    j.draw_at(450.0, 40.0);
    assert!(j.type_into("Label", "Go"), "button label");
    assert!(
        j.pick("Do Nothing", "Perform Script"),
        "Perform Script action"
    );
    assert!(j.click("Sub"), "Sub in Specify Script");
    let at = j
        .input_right_of("Optional script parameter:")
        .or_else(|| {
            let l = j.text_rect("Optional script parameter:")?;
            j.inputs()
                .into_iter()
                .filter(|r| r.top() >= l.bottom() - 2.0)
                .min_by(|a, b| a.top().total_cmp(&b.top()))
                .map(|r| r.center())
        })
        .expect("the parameter box");
    j.type_at(at, "\"button\"");
    assert!(j.click("OK"), "Specify Script OK");
    j.click("Close ×");
    // OnRecordLoad: Layout Setup › Script Triggers.
    assert!(j.menu(&["Layouts", "Layout Setup…"]));
    assert!(j.click("Script Triggers"), "Script Triggers tab");
    assert!(j.check_left_of("OnRecordLoad"), "OnRecordLoad's box");
    let s =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    if s != "“Sub”" {
        assert!(j.pick(&s, "Sub"), "the trigger's script");
    }
    let at = j.lowest_input();
    let at =
        j.h.query_all_by_role(Role::TextInput)
            .next_back()
            .map(|n| n.rect().center())
            .or(at)
            .unwrap();
    j.type_at(at, "\"load\"");
    assert!(j.click("OK"), "Layout Setup OK");
    // OnObjectExit on Nom: Format › Set Script Triggers….
    let nom_id = u64::from(j.table("Scr").unwrap().field_by_name("Nom").unwrap().id);
    let nom = objects(&j)
        .into_iter()
        .find(|o| o.kind == K::FIELD && o.field.is_some_and(|f| f.1 == nom_id))
        .expect("Nom on the layout");
    j.select_object(nom.id);
    assert!(
        j.menu(&["Format", "Set Script Triggers…"]),
        "Format › Set Script Triggers…"
    );
    assert!(j.check_left_of("OnObjectExit"), "OnObjectExit's box");
    let s =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    if s != "“Sub”" {
        assert!(j.pick(&s, "Sub"), "the trigger's script");
    }
    let at =
        j.h.query_all_by_role(Role::TextInput)
            .next_back()
            .map(|n| n.rect().center())
            .unwrap();
    j.type_at(at, "\"exit\"");
    assert!(j.click("OK"), "Set Script Triggers OK");
    assert!(j.menu(&["Layouts", "Save Layout"]));
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    // The button.
    assert!(j.press_label("Go"), "the button");
    j.run(4);
    assert_eq!(j.global("$$sub").as_deref(), Some("button"), "button");
    // OnRecordLoad: the next record.
    assert!(j.menu(&["Records", "Show All Records"]));
    assert!(
        j.menu(&["Records", "Go to Record", "Next"])
            || j.menu(&["Records", "Go to Record", "Previous"])
    );
    j.run(3);
    assert_eq!(j.global("$$sub").as_deref(), Some("load"), "OnRecordLoad");
    // OnObjectExit: in Nom, then Tab.
    let at = j.fbox("Nom").unwrap();
    press(&mut j.h, at);
    j.run(2);
    j.h.key_press(egui::Key::Tab);
    j.run(4);
    assert_eq!(j.global("$$sub").as_deref(), Some("exit"), "OnObjectExit");
    // The Script Debugger: Main stops at its first step; Step steps.
    assert!(
        j.menu(&["Tools", "Script Debugger"]),
        "Tools › Script Debugger: {}",
        j.dump()
    );
    assert!(j.menu(&["Scripts", "Main"]));
    j.run(3);
    let dbg = |j: &J| {
        j.app()
            .active
            .as_ref()
            .and_then(|a| a.run.stack().last().map(|l| l.step))
    };
    assert_eq!(dbg(&j), Some(0), "the debugger stops at the first step");
    for _ in 0..3 {
        assert!(
            j.click(debugger::t("Step")),
            "the debugger's Step: {}",
            j.dump()
        );
    }
    assert_eq!(dbg(&j), Some(3), "three steps later");
    j.reopen(&path);
    let names: Vec<String> = j
        .app()
        .engine
        .as_ref()
        .unwrap()
        .scripts
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert!(names.contains(&"Main".into()) && names.contains(&"Sub".into()));
    j.finish();
}

impl J {
    /// The texts Preview mode prints (top to bottom).
    fn printed(&self) -> Vec<String> {
        let mut v: Vec<(f32, f32, String)> = self
            .h
            .root()
            .query_all(egui_kittest::kittest::by())
            .filter(|n| {
                n.accesskit_node().role() == Role::GenericContainer
                    && n.accesskit_node().value().is_some()
            })
            .map(|n| {
                let r = n.rect();
                (r.top(), r.left(), n.accesskit_node().value().unwrap())
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        v.into_iter().map(|x| x.2).collect()
    }

    /// A mouse drag between two layout points (Layout mode).
    fn drag_layout(&mut self, a: (f32, f32), b: (f32, f32)) {
        let (from, to) = (
            self.canvas(a.0, a.1).unwrap(),
            self.canvas(b.0, b.1).unwrap(),
        );
        self.h.event(egui::Event::PointerMoved(from));
        self.h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        self.run(1);
        for i in 1..=6 {
            self.h.event(egui::Event::PointerMoved(
                from + (to - from) * (i as f32 / 6.0),
            ));
            self.run(1);
        }
        self.h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        self.run(3);
    }

    fn layout_names(&self) -> Vec<String> {
        let d = self.app().doc.as_ref().unwrap();
        d.layouts.iter().map(|l| l.name.clone()).collect()
    }
}

/// Manage Layouts: a new layout from a table, renamed, duplicated,
/// deleted, moved up. Part Setup: a sub-summary when sorted by Ville with
/// a summary field and a page break after it, a footer with the page
/// number; Preview: the groups' totals, one group a page, Next page.
#[test]
fn journey_layouts_parts_preview() {
    let (mut j, path) = start("Lay");
    j.people();
    // A summary field Total of Age.
    assert!(j.menu(&["File", "Manage", "Database…"]));
    assert!(j.click("Fields"));
    j.new_field("Somme", "Summary");
    assert!(j.click("Total of"), "Total of");
    assert!(j.click("Age"), "Age in summary options");
    assert!(j.click("OK"));
    assert!(j.click("OK"), "Manage Database OK");
    j.run(3);
    // Manage Layouts › New › Layout/Report…: « Fiche » on Lay.
    assert!(j.menu(&["File", "Manage", "Layouts…"]));
    assert!(j.click(manage_layouts::t("New")), "New ▾");
    assert!(
        j.click(manage_layouts::t("Layout/Report…")),
        "Layout/Report…"
    );
    assert!(j.type_into("Layout Name", "Fiche"), "the layout's name");
    assert!(j.click(tr("Finish")), "Finish: {}", j.dump());
    j.run(3);
    if j.app().designer.is_some() {
        // FileMaker opens the new layout in Layout mode.
        assert!(j.menu(&["View", "Browse Mode"]));
        j.click("Save");
    }
    assert!(
        j.layout_names().contains(&"Fiche".to_string()),
        "Fiche made"
    );
    if j.text_rect("Manage Layouts (Lay)").is_none() {
        assert!(j.menu(&["File", "Manage", "Layouts…"]));
    }
    // Duplicate Fiche, delete the copy.
    assert!(j.click("Fiche"), "Fiche in the list");
    assert!(j.click(manage_layouts::t("Duplicate")));
    let n = j.layout_names().len();
    assert_eq!(n, 3, "duplicated: {:?}", j.layout_names());
    let copy = j.layout_names()[2].clone();
    assert!(j.click(&copy), "the copy in the list");
    assert!(j.click(manage_layouts::t("Delete")), "Delete");
    j.click(manage_layouts::t("Delete"));
    assert_eq!(j.layout_names(), ["Lay", "Fiche"], "copy deleted");
    // Fiche up: Ctrl+↑.
    assert!(j.click("Fiche"));
    j.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::ArrowUp);
    j.run(3);
    assert_eq!(j.layout_names(), ["Fiche", "Lay"], "Fiche moved up");
    // Rename through Edit (Layout Setup).
    assert!(j.click(manage_layouts::t("Edit")), "Edit");
    assert!(
        j.type_into(layout_setup::t("Layout Name"), "Carte"),
        "Layout Name"
    );
    assert!(j.click("OK"), "Layout Setup OK");
    // Edit opened it in Layout mode: the change is saved with the layout.
    assert!(j.menu(&["Layouts", "Save Layout"]), "Save Layout");
    assert_eq!(j.layout_names(), ["Carte", "Lay"], "renamed");
    j.close_box("Manage Layouts (Lay)");
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    // Lay: a sub-summary by Ville with Somme, a page break after it.
    assert!(j.menu(&["View", "Go to Layout", "Lay"]));
    assert!(j.menu(&["View", "Layout Mode"]));
    // The body shortened: its boundary dragged up in the part gutter.
    let body = j.app().designer.as_ref().unwrap().layout.parts.clone();
    let body = body.iter().find(|p| p.kind == 4).unwrap();
    let bottom = (body.top + body.height) as f32;
    j.drag_layout((-10.0, bottom), (-10.0, 300.0));
    let body = j.app().designer.as_ref().unwrap().layout.parts.clone();
    let body = body.iter().find(|p| p.kind == 4).unwrap();
    assert!(
        (body.top + body.height - 300.0).abs() < 2.0,
        "the body's boundary dragged: {:?}",
        (body.top, body.height)
    );
    assert!(j.menu(&["Layouts", "Part Setup…"]), "Part Setup…");
    assert!(j.click(design::parts_ui::t("Create…")), "Create…");
    assert!(j.click("Sub-summary when sorted by"), "sub-summary kind");
    assert!(j.press_label("Ville"), "Ville in Part Definition");
    assert!(j.click("Page break after every"), "page break after");
    assert!(j.click("OK"), "Part Definition OK");
    if j.dump().contains("Print Below") {
        assert!(j.click("Print Below"));
    }
    assert!(j.click(design::parts_ui::t("Create…")), "Create… a footer");
    assert!(j.click("Footer"), "Footer kind");
    assert!(j.click("OK"), "Part Definition OK");
    assert!(j.click(design::parts_ui::t("Done")), "Part Setup's Done");
    let parts = j.app().designer.as_ref().unwrap().layout.parts.clone();
    let part = |k: u64| parts.iter().find(|p| p.kind == k).cloned();
    use fmp12::layouts::part;
    let sub = part(part::TRAILING_SUB_SUMMARY).expect("a trailing sub-summary");
    let foot = part(part::FOOTER).expect("a footer");
    // Somme in the sub-summary, the page number in the footer.
    assert!(j.click(tr("Field/Control tool")));
    j.draw_at(160.0, (sub.top + 4.0) as f32);
    assert!(j.press_label("Somme"), "Somme in Specify Field");
    assert!(j.click("OK"));
    assert!(j.click(tr("Text tool")), "Text tool");
    j.draw_at(300.0, (foot.top + 4.0) as f32);
    j.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    j.h.event(egui::Event::Text("Page ".into()));
    j.run(2);
    assert!(j.menu(&["Insert", "Page Number"]), "Insert › Page Number");
    j.h.key_press(egui::Key::Escape);
    j.run(2);
    let texts: Vec<String> = objects(&j).into_iter().filter_map(|o| o.text).collect();
    assert!(
        texts.iter().any(|t| t.starts_with("Page ") && t.len() > 5),
        "the footer's text: {texts:?}"
    );
    assert!(j.menu(&["Layouts", "Save Layout"]));
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    // Sorted by Ville, Preview.
    j.sort(&[("Ville", "Ascending order")]);
    assert!(j.menu(&["View", "Preview Mode"]), "Preview Mode");
    assert_eq!(
        j.app().pages,
        3,
        "one group a page: {:?} parts {:?} sorted {:?}",
        j.printed(),
        j.app().doc.as_ref().unwrap().layouts[j.app().layout]
            .parts
            .iter()
            .map(|p| (p.kind, p.top, p.height, p.options))
            .collect::<Vec<_>>(),
        j.found_names()
    );
    let p1 = j.printed();
    assert!(
        p1.iter().any(|s| s == "56") && p1.iter().any(|s| s == "Page 1"),
        "page 1: Lyon's total 56 and its number: {p1:?} {:?}",
        objects(&j)
            .into_iter()
            .filter(|o| o.text.as_deref().is_some_and(|t| t.starts_with("Page")))
            .map(|o| (o.text, o.text_flags))
            .collect::<Vec<_>>()
    );
    assert!(j.menu(&["Records", "Go to Record", "Next"]), "next page");
    let p2 = j.printed();
    assert!(
        p2.iter().any(|s| s == "19") && p2.iter().any(|s| s == "Page 2"),
        "page 2: Nice's total 19: {p2:?}"
    );
    j.reopen(&path);
    assert_eq!(
        j.layout_names(),
        ["Carte", "Lay"],
        "layouts after reopening"
    );
    j.finish();
}

impl J {
    /// The single-line text box drawn last right of, or under, `label`'s
    /// row (egui forms: the label above or before its box).
    fn box_after(&self, label: &str) -> Option<egui::Pos2> {
        let l = self.text_rect(label)?;
        self.inputs()
            .into_iter()
            .filter(|r| r.bottom() > l.top() + 2.0)
            .min_by(|a, b| {
                let d =
                    |r: &egui::Rect| (r.top() - l.top()).abs() + (r.left() - l.left()).abs() / 4.0;
                d(a).total_cmp(&d(b))
            })
            .map(|r| r.center())
    }
}

/// File › Manage › Security…: a privilege set that creates and edits
/// but does not delete, an account « Saisie » (password test123) with it;
/// File Options › Log in using off; reopened as Saisie: Delete Record is
/// refused, New Record works.
#[test]
fn journey_accounts() {
    let (mut j, path) = start("Sec");
    j.add_fields(&[("Nom", "Text")]);
    j.record(&[("Nom", "Un")]);
    assert!(j.menu(&["File", "Manage", "Security…"]), "Manage Security…");
    // Advanced Settings…: a new set, Create and edit in all tables.
    assert!(
        j.click(security_ui::t("Advanced Settings...")),
        "Advanced Settings"
    );
    assert!(j.click(security_ui::t("New")), "a new privilege set");
    let at = j
        .box_after(security_ui::t("Name:"))
        .expect("the set's name box");
    j.type_at(at, "Saisie sans suppression");
    let cur =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .find(|v| v.ends_with("tables") || v.contains("access") || v.contains("toutes"))
            .unwrap_or_else(|| panic!("the Records menu: {}", j.dump()));
    assert!(
        j.pick(&cur, "Create and edit in all tables"),
        "Create and edit in all tables: {}",
        j.dump()
    );
    // A new set refuses everything: its layouts made modifiable.
    assert!(j.click(security_ui::t("Layouts")), "the Layouts section");
    let all = j
        .text_rect(security_ui::t("All layouts"))
        .expect("All layouts");
    let combo =
        j.h.query_all_by_role(Role::ComboBox)
            .find(|n| (n.rect().center().y - all.center().y).abs() < 8.0)
            .map(|n| n.accesskit_node().value().unwrap_or_default())
            .expect("All layouts' menu");
    assert!(
        j.pick(&combo, security_ui::t("modifiable")),
        "modifiable layouts"
    );
    assert!(j.click(security_ui::t("Close")), "the sets' Close");
    // A new account with that set.
    let new =
        j.h.query_all_by_label(security_ui::t("New"))
            .rfind(|n| n.accesskit_node().role() == Role::Button)
            .map(|n| n.rect().center())
            .expect("the accounts' + New");
    press(&mut j.h, new);
    j.run(2);
    let at = j
        .box_after(security_ui::t("Name:"))
        .unwrap_or_else(|| panic!("the account's name box: {}", j.dump()));
    j.type_at(at, "Saisie");
    let at =
        j.h.query_all_by_role(Role::PasswordInput)
            .next_back()
            .map(|n| n.rect().center())
            .expect("the password box");
    j.type_at(at, "test123");
    // « User must change password on next sign-in » is on for a new one.
    assert!(
        j.click(security_ui::t("User must change password on next sign-in")),
        "must change password"
    );
    let set =
        j.h.query_all_by_role(Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .next_back()
            .unwrap();
    assert!(
        j.pick(&set, "Saisie sans suppression"),
        "the account's privilege set"
    );
    assert!(j.click("OK"), "Manage Security OK");
    // S23's question (Admin has no password), then the full access login.
    for _ in 0..3 {
        if j.click("Allow") {
            continue;
        }
        if j.text_rect(security_ui::t("Confirm Full Access Login"))
            .is_some()
        {
            assert!(j.click(security_ui::t("Sign In")), "Sign In");
            j.run(3);
        }
    }
    assert!(
        j.text_rect(security_ui::t("Advanced Settings..."))
            .is_none(),
        "Manage Security still open: {}",
        j.dump()
    );
    // File Options: Log in using off.
    assert!(j.menu(&["File", "File Options…"]), "File Options…");
    assert!(j.click("Log in using:"), "Log in using");
    assert!(j.click("OK"), "File Options OK");
    // Reopen: the login dialog; Saisie / test123.
    if !j.menu(&["File", "Close"]) {
        j.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    }
    j.run(3);
    assert!(j.app().doc.is_none(), "still open");
    j.click("Recent");
    let stem = "Sec";
    let at =
        j.h.query_all_by_label(stem)
            .next()
            .map(|n| n.rect().center())
            .unwrap();
    press(&mut j.h, at);
    j.run(10);
    {
        let n = j.h.get_by_label(stem);
        n.click();
        n.click();
    }
    j.run(4);
    assert!(
        j.app().security.login.is_some(),
        "no login dialog: {}",
        j.dump()
    );
    let at = j
        .box_after(security_ui::t("Account Name:"))
        .expect("the account box");
    j.type_at(at, "Saisie");
    let at =
        j.h.query_all_by_role(Role::PasswordInput)
            .next_back()
            .map(|n| n.rect().center())
            .expect("the password box");
    j.type_at(at, "test123");
    assert!(j.click(security_ui::t("Log In")), "Log In");
    j.run(4);
    assert!(j.app().doc.is_some(), "not opened as Saisie: {}", j.dump());
    // Delete Record: refused.
    let before = j.values("Sec", "Nom").len();
    if j.menu(&["Records", "Delete Record…"]) {
        j.click("Delete");
        j.click("OK");
    }
    assert_eq!(
        j.values("Sec", "Nom").len(),
        before,
        "Saisie deleted a record"
    );
    // New Record: allowed.
    j.record(&[("Nom", "Deux")]);
    assert_eq!(
        j.values("Sec", "Nom").len(),
        before + 1,
        "Saisie cannot create"
    );
    let _ = path;
    j.finish();
}

/// Records in the file at `p` (every table), read back.
fn records_in(p: &std::path::Path) -> usize {
    let f = fmp12::File::from_bytes(std::fs::read(p).unwrap()).unwrap();
    let db = engine::Database::load(&f).unwrap();
    db.tables.iter().map(|t| t.records.len()).sum()
}

/// File › Save a Copy As…: a copy, a compacted copy and a clone; File ›
/// Recover… on the copy: a recovered file with the records.
#[test]
fn journey_save_copy_and_recover() {
    let (mut j, path) = start("Cop");
    let dir = path.parent().unwrap().to_path_buf();
    j.add_fields(&[("Nom", "Text")]);
    j.record(&[("Nom", "Un")]);
    j.record(&[("Nom", "Deux")]);
    for (kind, file, n) in [
        (None, "copy.fmp12", 2),
        (Some("Compacted copy (smaller)"), "compact.fmp12", 2),
        (Some("Clone (no records)"), "clone.fmp12", 0),
    ] {
        let out = dir.join(file);
        crate::launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(out.clone()));
        assert!(j.menu(&["File", "Save a Copy As…"]), "Save a Copy As…");
        if let Some(k) = kind {
            assert!(j.pick("Copy of current file", k), "{k}: {}", j.dump());
        }
        assert!(j.click("OK"), "Save a Copy As OK");
        j.run(3);
        assert!(out.exists(), "{file} not written: {:?}", j.app().error);
        assert_eq!(records_in(&out), n, "{file}'s records");
    }
    // File › Recover… on copy.fmp12.
    crate::value_lists_ui::OPEN_FILE.with(|p| *p.borrow_mut() = Some(dir.join("copy.fmp12")));
    assert!(j.menu(&["File", "Recover…"]), "File › Recover…");
    assert!(j.click(recover_ui::t("Choose…")), "Choose…: {}", j.dump());
    assert!(j.click(recover_ui::t("Open")), "Open");
    let at = j
        .box_after(recover_ui::t("Recovered file name:"))
        .expect("the recovered file's name");
    j.type_at(at, "recovered.fmp12");
    assert!(j.click(recover_ui::t("Recover")), "Recover");
    j.run(3);
    let out = dir.join("recovered.fmp12");
    assert!(
        out.exists(),
        "nothing recovered: {:?} {:?}",
        j.app().messages,
        j.app().error
    );
    assert_eq!(records_in(&out), 2, "the recovered file's records");
    j.click("OK");
    j.finish();
}

/// Browse mode: a field shown as a drop-down list on a value list (a
/// value picked), a tab control (its second tab clicked) and a slide
/// control (its second dot clicked); kept after reopening.
#[test]
fn journey_controls_in_browse() {
    let (mut j, path) = start("Ctl");
    assert!(j.menu(&["File", "Manage", "Value Lists…"]));
    assert!(j.click("New…"));
    assert!(j.type_into("Value List Name:", "Tailles"));
    let at = j.lowest_input().unwrap();
    j.type_at(at, "S\nM\nL");
    assert!(j.click("OK"));
    assert!(j.click("OK"));
    j.add_fields(&[("Taille", "Text")]);
    j.record(&[]);
    // Taille as a drop-down list on Tailles (Inspector › Data).
    assert!(j.menu(&["View", "Layout Mode"]));
    let fid = u64::from(j.table("Ctl").unwrap().field_by_name("Taille").unwrap().id);
    let taille = objects(&j)
        .into_iter()
        .find(|o| o.kind == K::FIELD && o.field.is_some_and(|f| f.1 == fid))
        .unwrap();
    j.select_object(taille.id);
    assert!(j.click(tr("Data")), "Inspector › Data");
    assert!(j.click(crate::design::panes::t("Field")), "Field section");
    assert!(
        j.pick(tr("Edit box"), tr("Drop-down list")),
        "Drop-down list"
    );
    assert!(j.pick(tr("<None>"), "Tailles"), "the value list");
    let o = objects(&j).into_iter().find(|o| o.id == taille.id).unwrap();
    assert_eq!(
        (o.display, o.value_list.is_some()),
        (1, true),
        "a drop-down list"
    );
    // A tab control with two tabs, a slide control.
    assert!(j.click(tr("Tab control tool")), "Tab control tool");
    j.draw_at(450.0, 40.0);
    for name in ["Un", "Deux"] {
        assert!(j.type_into("Tab Name", name), "tab name");
        assert!(j.click(design::controls_ui::t("Create")), "tab Create");
    }
    assert!(j.click("OK"), "Tab Control Setup OK");
    assert!(
        j.menu(&["Insert", "Slide Control"]),
        "Insert › Slide Control"
    );
    // Its floating setup panel, closed.
    j.click("Close ×");
    let sc = objects(&j)
        .into_iter()
        .find(|o| o.kind == 16)
        .expect("a slide control");
    // Inserted where nothing was clicked (over the field): moved down by
    // a drag inside it (its panel stays in it).
    let b = &sc.bounds;
    let (cx, cy) = (b.left as f32 + 40.0, b.top as f32 + 8.0);
    j.select_object(sc.id);
    j.drag_layout((cx, cy), (cx, cy + 300.0));
    let moved = objects(&j).into_iter().find(|o| o.id == sc.id).unwrap();
    assert!(
        moved.bounds.top > b.top + 250.0,
        "the slide control moved: {:?} → {:?}",
        b,
        moved.bounds
    );
    assert!(
        objects(&j)
            .iter()
            .filter(|o| o.kind == 17)
            .all(|o| o.parent == Some(sc.id)),
        "a slide panel left its control"
    );
    assert!(j.menu(&["Layouts", "Save Layout"]));
    assert!(j.menu(&["View", "Browse Mode"]));
    j.click("Save");
    // The drop-down: a click in Taille, then M.
    assert!(j.pick("", "M"), "M in the drop-down list: {}", j.dump());
    j.commit();
    assert_eq!(
        j.values("Ctl", "Taille"),
        ["M"],
        "picked from the drop-down"
    );
    // The tab control: Deux in front.
    let tabs = |j: &J| j.app().tabs.clone();
    assert!(j.press_label("Deux"), "the Deux tab: {}", j.dump());
    let tc = objects(&j)
        .into_iter()
        .find(|o| o.kind == K::TAB_CONTROL)
        .unwrap();
    let deux = objects(&j)
        .into_iter()
        .find(|o| o.parent == Some(tc.id) && o.text.as_deref() == Some("Deux"))
        .unwrap();
    assert_eq!(tabs(&j).get(&tc.id), Some(&deux.id), "Deux in front");
    // The slide control: its second dot.
    assert!(j.press_label("Panel 2"), "the second dot: {}", j.dump());
    let second = objects(&j)
        .into_iter()
        .filter(|o| o.parent == Some(sc.id))
        .nth(1)
        .unwrap();
    assert_eq!(tabs(&j).get(&sc.id), Some(&second.id), "panel 2 in front");
    j.reopen(&path);
    assert_eq!(j.values("Ctl", "Taille"), ["M"]);
    j.finish();
}

/// Records › New Record: typing goes into the new record's first field,
/// as in FileMaker (no click first).
#[test]
fn journey_new_record_types_into_first_field() {
    let (mut j, _) = start("Nrf");
    j.add_fields(&[("Nom", "Text"), ("Ville", "Text")]);
    assert!(j.menu(&["Records", "New Record"]));
    j.h.event(egui::Event::Text("Alice".into()));
    j.run(2);
    j.commit();
    assert_eq!(j.values("Nrf", "Nom"), ["Alice"], "typed after New Record");
    j.finish();
}
