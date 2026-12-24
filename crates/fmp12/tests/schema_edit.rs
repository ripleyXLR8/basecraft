//! Schema editing: tables, fields and options written by `schema_edit`
//! read back through the reader (and, where present, the templates).

// Helpers outside #[test] functions may unwrap, expect and panic too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use fmp12::schema::{AutoStamp, DataType, FieldKind, Indexing, SummaryOp};
use fmp12::schema_edit::{Editor, FieldSpec, FieldType};

fn reopen(bytes: Vec<u8>) -> fmp12::File {
    let f = fmp12::File::from_bytes(bytes).unwrap();
    // Every leaf decodes and the entries are in store order.
    let mut es = fmp12::write::entries(&f).unwrap();
    fmp12::write::drop_leftovers(&mut es);
    for w in es.windows(2) {
        assert!(fmp12::write::sort_key(&w[0]) <= fmp12::write::sort_key(&w[1]));
    }
    f
}

/// A table with one field of each kind and option, built on a new file.
fn people() -> (fmp12::File, u32) {
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Contacts").unwrap()).unwrap();
    let mut ed = Editor::open(&file).unwrap();
    let (t, _, layout) = ed.add_table("People").unwrap();
    assert!(layout.is_some());
    let mut id = FieldSpec::new("Id", DataType::Number);
    id.auto_enter.serial = Some("1".into());
    id.validation.unique = true;
    ed.add_field(t, &id).unwrap();
    let mut name = FieldSpec::new("Name", DataType::Text);
    name.validation.not_empty = true;
    name.comment = "Full name".into();
    ed.add_field(t, &name).unwrap();
    let mut age = FieldSpec::new("Age", DataType::Number);
    age.validation.range = Some(("0".into(), "150".into()));
    age.validation.calculation = Some("Age >= 0".into());
    ed.add_field(t, &age).unwrap();
    let mut created = FieldSpec::new("Created", DataType::Timestamp);
    created.auto_enter.stamp = Some(AutoStamp::CreationTimestamp);
    ed.add_field(t, &created).unwrap();
    let mut country = FieldSpec::new("Country", DataType::Text);
    country.auto_enter.constant = Some("France".into());
    country.storage.indexing = Indexing::All;
    ed.add_field(t, &country).unwrap();
    let mut key = FieldSpec::new("Key", DataType::Text);
    key.auto_enter.calculation = Some("Get ( UUID )".into());
    ed.add_field(t, &key).unwrap();
    let mut g = FieldSpec::new("Global note", DataType::Text);
    g.storage.global = true;
    ed.add_field(t, &g).unwrap();
    let mut reps = FieldSpec::new("Phones", DataType::Text);
    reps.storage.repetitions = 3;
    ed.add_field(t, &reps).unwrap();
    ed.add_field(t, &FieldSpec::new("Photo", DataType::Container))
        .unwrap();
    ed.add_field(
        t,
        &FieldSpec::calculated("Label", DataType::Text, "Name & \" (\" & Age & \")\""),
    )
    .unwrap();
    let age_id = ed.field_id(t, "Age").unwrap();
    ed.add_field(
        t,
        &FieldSpec::summary("Total age", SummaryOp::Total, age_id),
    )
    .unwrap();
    (reopen(ed.finish().unwrap()), t)
}

#[test]
fn new_file_has_one_empty_table() {
    let f = reopen(fmp12::schema_edit::new_file("Contacts").unwrap());
    let tables = fmp12::schema::tables(&f).unwrap();
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].name, "Contacts");
    let tos = fmp12::graph::table_occurrences(&f).unwrap();
    assert_eq!(tos[0].name, "Contacts");
    let layouts = fmp12::layouts::layouts(&f).unwrap();
    assert!(layouts.iter().any(|l| l.name == "Contacts"));
}

#[test]
fn added_table_and_fields_read_back() {
    let (f, t) = people();
    let tables = fmp12::schema::tables(&f).unwrap();
    let p = tables.iter().find(|x| x.id == t).unwrap();
    assert_eq!(p.name, "People");
    let by = |n: &str| p.fields.values().find(|x| x.name == n).unwrap();
    assert!(by("Id").auto_serial());
    assert!(by("Id").validation().unique);
    assert_eq!(by("Id").indexing(), Indexing::Minimal);
    assert!(by("Name").validation().not_empty);
    assert_eq!(by("Name").comment, "Full name");
    assert!(by("Age").validation().range && by("Age").validation().calculation);
    assert_eq!(
        by("Created").auto_stamp(),
        Some(AutoStamp::CreationTimestamp)
    );
    assert!(by("Country").auto_constant());
    assert_eq!(by("Country").indexing(), Indexing::All);
    assert!(by("Key").auto_calculation());
    assert!(by("Global note").global());
    assert_eq!(by("Phones").max_repetitions(), 3);
    assert_eq!(by("Photo").data_type(), DataType::Container);
    assert_eq!(by("Label").kind(), FieldKind::Calculated);
    let total = by("Total age").summary().unwrap();
    assert_eq!(total.op, SummaryOp::Total);
    assert_eq!(p.fields[&total.field].name, "Age");
    // Occurrence and layout of the table.
    let to = fmp12::graph::table_occurrences(&f)
        .unwrap()
        .into_iter()
        .find(|o| o.base_table == t)
        .unwrap();
    assert_eq!(to.name, "People");
    let layouts = fmp12::layouts::layouts(&f).unwrap();
    let l = layouts.iter().find(|l| l.name == "People").unwrap();
    assert_eq!(l.table_occurrence & 0xFFF, to.id as u64);
    // Calculations decompile to their source, with names resolved.
    let ed = Editor::open(&f).unwrap();
    let label = ed.field_spec(t, ed.field_id(t, "Label").unwrap()).unwrap();
    assert_eq!(
        label.field_type,
        FieldType::Calculated {
            formula: "Name & \" (\" & Age & \")\"".into(),
            stored: true,
            context: None,
            skip_empty: false,
        }
    );
    let age = ed.field_spec(t, ed.field_id(t, "Age").unwrap()).unwrap();
    assert_eq!(age.validation.calculation.as_deref(), Some("Age >= 0"));
    assert_eq!(age.validation.range, Some(("0".into(), "150".into())));
    let key = ed.field_spec(t, ed.field_id(t, "Key").unwrap()).unwrap();
    assert_eq!(key.auto_enter.calculation.as_deref(), Some("Get ( UUID )"));
}

/// A line break typed inside quotes (U+E004, evaluated as a space) stays
/// U+E004 when another option of the field changes: it is not rewritten
/// as a real line break.
#[test]
fn rename_keeps_typed_line_break() {
    let (f, t) = people();
    let mut ed = Editor::open(&f).unwrap();
    let id = ed
        .add_field(
            t,
            &FieldSpec::calculated("Gap", DataType::Text, "\"a\u{E004}b\""),
        )
        .unwrap();
    ed.rename_field(t, id, "Gap 2").unwrap();
    let spec = ed.field_spec(t, id).unwrap();
    assert!(
        matches!(spec.field_type, FieldType::Calculated { ref formula, .. } if formula == "\"a\u{E004}b\""),
        "{:?}",
        spec.field_type
    );
}

#[test]
fn rename_and_delete() {
    let (f, t) = people();
    let mut ed = Editor::open(&f).unwrap();
    ed.rename_table(t, "Persons").unwrap();
    let name = ed.field_id(t, "Name").unwrap();
    ed.rename_field(t, name, "Full name").unwrap();
    assert!(
        ed.add_field(t, &FieldSpec::new("full NAME", DataType::Text))
            .is_err()
    );
    let photo = ed.field_id(t, "Photo").unwrap();
    ed.delete_field(t, photo).unwrap();
    // The calculation follows the rename (it stores field ids).
    let label = ed.field_spec(t, ed.field_id(t, "Label").unwrap()).unwrap();
    assert!(
        matches!(label.field_type, FieldType::Calculated { ref formula, .. } if formula.starts_with("Full name &"))
    );
    let f = reopen(ed.finish().unwrap());
    let tables = fmp12::schema::tables(&f).unwrap();
    let p = tables.iter().find(|x| x.id == t).unwrap();
    assert_eq!(p.name, "Persons");
    assert!(p.fields.values().any(|x| x.name == "Full name"));
    assert!(!p.fields.values().any(|x| x.name == "Photo"));
    let tos = fmp12::graph::table_occurrences(&f).unwrap();
    assert!(tos.iter().any(|o| o.name == "Persons"));
    assert!(
        fmp12::layouts::layouts(&f)
            .unwrap()
            .iter()
            .any(|l| l.name == "Persons")
    );
    let mut ed = Editor::open(&f).unwrap();
    ed.delete_table(t).unwrap();
    let f = reopen(ed.finish().unwrap());
    assert!(!fmp12::schema::tables(&f).unwrap().iter().any(|x| x.id == t));
    assert!(
        !fmp12::graph::table_occurrences(&f)
            .unwrap()
            .iter()
            .any(|o| o.base_table == t)
    );
}

#[test]
fn records_in_a_new_table() {
    let (f, t) = people();
    let tables = fmp12::schema::tables(&f).unwrap();
    let p = tables.iter().find(|x| x.id == t).unwrap();
    let id = |n: &str| *p.fields.iter().find(|(_, x)| x.name == n).unwrap().0;
    let mut recs = fmp12::schema::Records::new();
    recs.insert(
        1,
        [(id("Name"), "Ada".to_string()), (id("Age"), "36".into())].into(),
    );
    let out = fmp12::save::save_records(&f, &[(t, recs.clone())].into()).unwrap();
    let f = reopen(out);
    let back = fmp12::schema::records(&f, p).unwrap();
    assert_eq!(back, recs);
}

#[test]
fn bad_calculation_writes_nothing() {
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("T").unwrap()).unwrap();
    let mut ed = Editor::open(&file).unwrap();
    let t = ed.table_id("T").unwrap();
    let spec = FieldSpec::calculated("C", DataType::Number, "Nope + 1");
    assert!(ed.add_field(t, &spec).is_err());
    assert_eq!(ed.field_id(t, "C"), None);
}

/// Clients and Invoices on a new file. Returns the editor and (clients,
/// its occurrence, invoices, its occurrence).
fn shop() -> (Editor, [u32; 4]) {
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut ed = Editor::open(&file).unwrap();
    let c = ed.table_id("Clients").unwrap();
    for (n, d) in [
        ("Id", DataType::Number),
        ("Name", DataType::Text),
        ("City", DataType::Text),
    ] {
        ed.add_field(c, &FieldSpec::new(n, d)).unwrap();
    }
    let (i, ito, _) = ed.add_table("Invoices").unwrap();
    for (n, d) in [
        ("Id", DataType::Number),
        ("ClientId", DataType::Number),
        ("Amount", DataType::Number),
    ] {
        ed.add_field(i, &FieldSpec::new(n, d)).unwrap();
    }
    let cto = ed.occurrence_id("Clients").unwrap();
    (ed, [c, cto, i, ito])
}

#[test]
fn occurrences_relationships_and_value_lists_round_trip() {
    use fmp12::graph::{JoinOp, Predicate};
    use fmp12::schema_edit::{RelSide, RelationshipSpec};
    use fmp12::valuelists::Source;
    let (mut ed, [c, cto, i, ito]) = shop();
    let f = |ed: &Editor, t: u32, n: &str| ed.field_id(t, n).unwrap();
    let (cid, name, city) = (f(&ed, c, "Id"), f(&ed, c, "Name"), f(&ed, c, "City"));
    let (cl, amount) = (f(&ed, i, "ClientId"), f(&ed, i, "Amount"));
    // Clients -< Invoices: create and delete invoices, sorted by amount (desc).
    let mut spec = RelationshipSpec::equal(cto, cid, ito, cl);
    spec.right_options = RelSide {
        create: true,
        delete: true,
        sort: vec![(amount, true)],
    };
    spec.left_options.sort = vec![(name, false)];
    let r1 = ed.add_relationship(&spec).unwrap();
    // A second occurrence of Invoices, named differently, with every operator.
    let big = ed.add_occurrence(i, "Big invoices").unwrap();
    let ops = [
        JoinOp::Equal,
        JoinOp::NotEqual,
        JoinOp::Less,
        JoinOp::LessOrEqual,
        JoinOp::Greater,
        JoinOp::GreaterOrEqual,
        JoinOp::Cartesian,
    ];
    let preds: Vec<Predicate> = ops
        .iter()
        .map(|op| Predicate {
            op: *op,
            left_field: cid,
            right_field: amount,
        })
        .collect();
    let mut spec2 = RelationshipSpec::equal(cto, cid, big, amount);
    spec2.predicates = preds.clone();
    spec2.left_options.delete = true;
    // Creation needs = only; a duplicate pair or a cycle is refused.
    let mut bad = spec2.clone();
    bad.right_options.create = true;
    assert!(ed.add_relationship(&bad).is_err());
    let r2 = ed.add_relationship(&spec2).unwrap();
    assert!(ed.add_relationship(&spec).is_err());
    assert!(
        ed.add_relationship(&RelationshipSpec::equal(ito, cl, big, amount))
            .is_err()
    );
    // Value lists: custom, two fields, related only.
    let cities = ed
        .add_value_list("Cities", &Source::Custom("Paris\rLyon\rNice".into()))
        .unwrap();
    let names_src = Source::Field {
        to: cto,
        field: cid,
        second: Some((cto, name)),
        second_only: true,
        sort_by_second: true,
        related_from: None,
        resort: None,
    };
    let names = ed.add_value_list("Client names", &names_src).unwrap();
    let related = Source::Field {
        to: ito,
        field: amount,
        second: None,
        second_only: false,
        sort_by_second: false,
        related_from: Some(cto),
        resort: None,
    };
    let rel_vl = ed.add_value_list("Amounts", &related).unwrap();
    // SCH-06 §2.2: re-sort (Français) and a list of another file.
    let mut resorted = names_src.clone();
    if let Source::Field { resort, .. } = &mut resorted {
        *resort = Some(0x18);
    }
    let sorted_vl = ed.add_value_list("Sorted", &resorted).unwrap();
    let other = Source::External { source: 1, list: 2 };
    let other_vl = ed.add_value_list("Other", &other).unwrap();
    assert!(
        ed.add_value_list("Bad", &Source::External { source: 0, list: 2 })
            .is_err()
    );
    assert!(
        ed.add_value_list("cities", &Source::Custom("x".into()))
            .is_err()
    );
    // Rename an occurrence, then reopen.
    ed.rename_occurrence(big, "Large").unwrap();
    let file = reopen(ed.finish().unwrap());

    let tos = fmp12::graph::table_occurrences(&file).unwrap();
    let large = tos.iter().find(|o| o.id == big).unwrap();
    assert_eq!((large.name.as_str(), large.base_table), ("Large", i));
    assert!(large.width > 0.0 && large.left > 0.0);
    let rels = fmp12::graph::relationships(&file).unwrap();
    let a = rels.iter().find(|r| r.id == r1).unwrap();
    assert_eq!((a.left, a.right), (cto, ito));
    assert!(a.right_cascade_create() && a.right_cascade_delete());
    assert!(!a.left_cascade_create() && !a.left_cascade_delete());
    assert_eq!(a.right_sort.len(), 1);
    assert!(a.right_sort[0].descending && a.right_sort[0].field == amount);
    assert_eq!(a.left_sort[0].field, name);
    let b = rels.iter().find(|r| r.id == r2).unwrap();
    assert_eq!(b.predicates, preds);
    assert!(b.left_cascade_delete());
    let vls = fmp12::valuelists::value_lists(&file).unwrap();
    let by = |id: u32| vls.iter().find(|v| v.id == id).unwrap();
    assert_eq!(
        by(cities).source,
        Source::Custom("Paris\rLyon\rNice".into())
    );
    assert_eq!(by(names).source, names_src);
    assert_eq!(by(names).name, "Client names");
    assert_eq!(by(rel_vl).source, related);
    assert_eq!(by(sorted_vl).source, resorted);
    assert_eq!(by(other_vl).source, other);
    // The index by source `21/01/06`: type `00 02` for the other file's.
    let h = fmstore::valuelists::read_value_list_header(file.bytes()).unwrap();
    let kind = |id: u32| {
        h.by_source
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(k, _)| k[..2].to_vec())
    };
    assert_eq!(kind(other_vl), Some(vec![0, 2]));
    assert_eq!(kind(sorted_vl), Some(vec![0, 1]));

    // Edit and delete.
    let mut ed = Editor::open(&file).unwrap();
    let mut s = ed.relationship_spec(r1).unwrap();
    assert_eq!(s, spec);
    s.predicates.push(Predicate {
        op: JoinOp::Equal,
        left_field: city,
        right_field: amount,
    });
    s.right_options.sort.clear();
    ed.set_relationship(r1, &s).unwrap();
    ed.set_value_list(cities, "Towns", &Source::Custom("Oslo".into()))
        .unwrap();
    ed.delete_value_list(names).unwrap();
    ed.delete_relationship(r2).unwrap();
    // The last occurrence of a table stays.
    assert!(ed.delete_occurrence(cto).is_err());
    ed.delete_occurrence(big).unwrap();
    let file = reopen(ed.finish().unwrap());
    let rels = fmp12::graph::relationships(&file).unwrap();
    assert_eq!(rels.len(), 1);
    assert_eq!(rels[0].predicates.len(), 2);
    assert!(rels[0].right_sort.is_empty());
    assert!(
        !fmp12::graph::table_occurrences(&file)
            .unwrap()
            .iter()
            .any(|o| o.id == big)
    );
    let vls = fmp12::valuelists::value_lists(&file).unwrap();
    assert_eq!(vls.len(), 4);
    assert!(
        vls.iter()
            .any(|v| v.name == "Towns" && v.source == Source::Custom("Oslo".into()))
    );
}

#[test]
fn lookups_and_more_field_options_round_trip() {
    use fmp12::schema::{Lookup, NoMatch};
    use fmp12::schema_edit::RelationshipSpec;
    use fmp12::valuelists::Source;
    let (mut ed, [c, cto, i, ito]) = shop();
    let f = |ed: &Editor, t: u32, n: &str| ed.field_id(t, n).unwrap();
    let (cid, name) = (f(&ed, c, "Id"), f(&ed, c, "Name"));
    let (cl, amount) = (f(&ed, i, "ClientId"), f(&ed, i, "Amount"));
    let vl = ed
        .add_value_list("Cities", &Source::Custom("Paris\rLyon".into()))
        .unwrap();
    // A lookup needs a relationship.
    let mut look = FieldSpec::new("Client name", DataType::Text);
    look.auto_enter.lookup = Some(Lookup {
        context: ito,
        from: cto,
        field: name,
        no_match: NoMatch::Constant("?".into()),
        copy_empty: false,
    });
    assert!(ed.add_field(i, &look).is_err());
    ed.add_relationship(&RelationshipSpec::equal(cto, cid, ito, cl))
        .unwrap();
    let lk = ed.add_field(i, &look).unwrap();
    let mut lower = look.clone();
    lower.name = "Lower".into();
    if let Some(l) = lower.auto_enter.lookup.as_mut() {
        l.no_match = NoMatch::Lower;
        l.copy_empty = true;
    }
    let lw = ed.add_field(i, &lower).unwrap();
    let mut serial = FieldSpec::new("Number", DataType::Number);
    serial.auto_enter.serial = Some("100".into());
    serial.auto_enter.serial_increment = 10;
    let sr = ed.add_field(i, &serial).unwrap();
    let mut town = FieldSpec::new("Town", DataType::Text);
    town.validation.value_list = Some(vl);
    town.validation.max_chars = Some(12);
    town.validation.message = Some("\"Pick a city\"".into());
    let tw = ed.add_field(c, &town).unwrap();
    let summary = |name: &str, op: SummaryOp, running: bool| FieldSpec {
        field_type: FieldType::Summary {
            op,
            field: amount,
            running,
            by: Some(cl),
        },
        ..FieldSpec::summary(name, op, amount)
    };
    let running = summary("Running", SummaryOp::Total, true);
    let rn = ed.add_field(i, &running).unwrap();
    let weighted = summary("Weighted", SummaryOp::Average, false);
    let wa = ed.add_field(i, &weighted).unwrap();
    let share = summary("Share", SummaryOp::FractionOfTotal, false);
    let fr = ed.add_field(i, &share).unwrap();
    // A restart needs a running total; a minimum takes no second field.
    assert!(
        ed.add_field(i, &summary("Bad", SummaryOp::Total, false))
            .is_err()
    );
    assert!(
        ed.add_field(i, &summary("Bad", SummaryOp::Minimum, false))
            .is_err()
    );

    let file = reopen(ed.finish().unwrap());
    let tables = fmp12::schema::tables(&file).unwrap();
    let inv = tables.iter().find(|t| t.id == i).unwrap();
    let l = inv.fields[&lk].lookup().unwrap();
    assert_eq!((l.context, l.from, l.field), (ito, cto, name));
    assert_eq!(l.no_match, NoMatch::Constant("?".into()));
    assert!(!l.copy_empty);
    let l = inv.fields[&lw].lookup().unwrap();
    assert_eq!(l.no_match, NoMatch::Lower);
    assert!(l.copy_empty);
    assert_eq!(inv.fields[&sr].serial_increment(), 10);
    assert!(inv.fields[&rn].summary_running());
    assert_eq!(inv.fields[&rn].summary_by(), Some(cl));
    assert_eq!(inv.fields[&wa].summary_by(), Some(cl));
    assert_eq!(inv.fields[&fr].summary_by(), Some(cl));
    let cli = tables.iter().find(|t| t.id == c).unwrap();
    let t = &cli.fields[&tw];
    assert_eq!(t.validation_value_list(), Some(vl));
    assert_eq!(t.max_size(), Some(12));
    assert!(t.validation().custom_message);
    // The editor reads every option back.
    let ed = Editor::open(&file).unwrap();
    assert_eq!(ed.field_spec(i, lk).unwrap(), look);
    assert_eq!(ed.field_spec(i, lw).unwrap(), lower);
    assert_eq!(ed.field_spec(i, sr).unwrap(), serial);
    assert_eq!(ed.field_spec(c, tw).unwrap(), town);
    assert_eq!(ed.field_spec(i, rn).unwrap(), running);
    assert_eq!(ed.field_spec(i, wa).unwrap(), weighted);
    assert_eq!(ed.field_spec(i, fr).unwrap(), share);
}

/// Names kept as long values in `[node].[16]` (FileMaker's Japanese,
/// Korean and Chinese templates): the editor finds and renames them.
#[test]
fn long_form_names() {
    use fmp12::save::{encode_text, path_elem};
    use fmp12::write::{Entry, Item, encode};
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("T").unwrap()).unwrap();
    let mut ed = Editor::open(&file).unwrap();
    let (t, _, _) = ed.add_table("People").unwrap();
    let f = ed
        .add_field(t, &FieldSpec::new("Name", DataType::Text))
        .unwrap();
    let file = reopen(ed.finish().unwrap());
    // Moves every name into its node form, as FileMaker writes them.
    let mut es = fmp12::write::entries(&file).unwrap();
    for name in ["People", "Name"] {
        let inline = encode(&Item::Kv {
            key: 16,
            data: encode_text(name),
        });
        let text = encode_text(name);
        while let Some(at) = es.iter().position(|e| e.item == inline) {
            let sub = [es.remove(at).path, vec![path_elem(16)]].concat();
            es.push(Entry {
                path: sub.clone(),
                item: vec![0x80],
            });
            // SCH-02 §2.8: key 00 = byte length and character count.
            let head = [
                (text.len() as u32).to_be_bytes(),
                (name.chars().count() as u32).to_be_bytes(),
            ]
            .concat();
            for (key, data) in [(0, head), (1, text.clone())] {
                es.push(Entry {
                    path: sub.clone(),
                    item: encode(&Item::Kv { key, data }),
                });
            }
        }
    }
    fmp12::write::sort(&mut es);
    let file = reopen(fmp12::write::build(&file.bytes()[..fmp12::SECTOR], &es).unwrap());
    let mut ed = Editor::open(&file).unwrap();
    assert_eq!(ed.table_id("People"), Some(t));
    assert_eq!(ed.field_id(t, "Name"), Some(f));
    ed.rename_table(t, "Folks").unwrap();
    ed.rename_field(t, f, "Nom").unwrap();
    let file = reopen(ed.finish().unwrap());
    let tables = fmp12::schema::tables(&file).unwrap();
    let tb = tables.iter().find(|x| x.id == t).unwrap();
    assert_eq!(tb.name, "Folks");
    assert_eq!(tb.fields[&f].name, "Nom");
    // The occurrence and layout named after the table follow it.
    let tos = fmp12::graph::table_occurrences(&file).unwrap();
    assert!(tos.iter().any(|o| o.name == "Folks"));
    let lays = fmp12::layouts::layouts(&file).unwrap();
    assert!(lays.iter().any(|l| l.name == "Folks"));
    assert!(!lays.iter().any(|l| l.name.contains("People")));
}

/// Renaming a table renames the layout of its occurrence, not a layout of
/// the same name on another table's occurrence.
#[test]
fn rename_table_keeps_other_layouts() {
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("T").unwrap()).unwrap();
    let mut ed = Editor::open(&file).unwrap();
    let (t, _, own) = ed.add_table("People").unwrap();
    let (_, other_to, _) = ed.add_table("Other").unwrap();
    let other = ed.new_layout(other_to, "People").unwrap();
    ed.rename_table(t, "Folks").unwrap();
    let file = reopen(ed.finish().unwrap());
    let lays = fmp12::layouts::layouts(&file).unwrap();
    let name = |id: u32| lays.iter().find(|l| l.id == id).unwrap().name.clone();
    assert_eq!(name(own.unwrap()), "Folks");
    assert_eq!(name(other), "People");
}

/// A new table (first field 6) and a deleted one (a gap in the table order
/// index) pass fmstore's consistency check (STO-06) and read back.
#[test]
fn new_and_deleted_tables_pass_the_check() {
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("T").unwrap()).unwrap();
    let mut ed = Editor::open(&file).unwrap();
    let (a, _, _) = ed.add_table("A").unwrap();
    let (b, _, _) = ed.add_table("B").unwrap();
    let f = ed
        .add_field(b, &FieldSpec::new("X", DataType::Text))
        .unwrap();
    assert_eq!(f, 6);
    ed.delete_table(a).unwrap();
    let bytes = ed.finish().unwrap();
    let report = fmstore::recover::check(&bytes);
    assert!(report.ok(), "{:?}", report.codes());
    let file = reopen(bytes);
    let tables = fmp12::schema::tables(&file).unwrap();
    assert!(!tables.iter().any(|x| x.id == a));
    let tb = tables.iter().find(|x| x.id == b).unwrap();
    assert_eq!(tb.fields[&6].name, "X");
}

/// SCH-04 v1.4 §2.7, G01–G05: the file `G2` rebuilt (`fnd` at 20, 20, then
/// `C`, `D`, `H` cascaded, order `H`, `D`, `C`, `fnd`), then `fnd` moved
/// and resized, `C` collapsed once, `H` twice; `D` untouched.
#[test]
fn graph_boxes_states_and_order() {
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
    let mut ed = Editor::open(&f).unwrap();
    let tos = |ed: Editor| fmp12::graph::table_occurrences(&reopen(ed.finish().unwrap())).unwrap();
    let t = fmp12::schema::tables(&f).unwrap()[0].id;
    let fnd = fmp12::graph::table_occurrences(&f).unwrap()[0].id;
    let mut ids = [fnd; 4];
    for (i, (n, x, y)) in [("C", 250.0, 74.0), ("D", 280.0, 104.0), ("H", 310.0, 134.0)]
        .into_iter()
        .enumerate()
    {
        let to = ed.add_occurrence(t, n).unwrap();
        ed.set_occurrence_box(to, [x, y, 131.0, 111.0], 0).unwrap();
        ids[i + 1] = to;
    }
    ed.set_occurrence_box(fnd, [20.0, 20.0, 131.0, 111.0], 0)
        .unwrap();
    // Touching `fnd` put it first; the others then, as in `G2`.
    for to in [ids[1], ids[2], ids[3]] {
        ed.occurrence_to_front(to).unwrap();
    }
    let [_, c, d, h] = ids;
    let g2 = reopen(ed.finish().unwrap());
    let before = fmp12::graph::table_occurrences(&g2).unwrap();
    let mut ed = Editor::open(&g2).unwrap();
    let order = |v: &[fmp12::graph::TableOccurrence]| {
        let mut o: Vec<_> = v.iter().map(|x| (x.order, x.id)).collect();
        o.sort();
        o.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    assert_eq!(order(&before), [h, d, c, fnd]);
    let d_before = before.iter().find(|x| x.id == d).unwrap().clone();
    // T11: an occurrence added in the graph has the 🔸 u32 80.
    assert_eq!(d_before.collapsed_height, 0x50);
    // G01: fnd resized by +40 / +41 and moved by +20 / +30.
    ed.set_occurrence_box(fnd, [40.0, 50.0, 171.0, 152.0], 0)
        .unwrap();
    // G02, G03: one click on C's button, two on H's (113: kept as given).
    ed.set_occurrence_box(c, [250.0, 74.0, 131.0, 113.0], 1)
        .unwrap();
    ed.set_occurrence_box(h, [310.0, 134.0, 131.0, 113.0], 1)
        .unwrap();
    ed.set_occurrence_box(h, [310.0, 134.0, 131.0, 113.0], 2)
        .unwrap();
    let after = tos(ed);
    let get = |id| after.iter().find(|x| x.id == id).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
    // The 24 bytes after the base table: box, 🔸 u32, state.
    let tail = |o: &fmp12::graph::TableOccurrence| hex(&o.raw[o.raw.len() - 28..o.raw.len() - 4]);
    assert_eq!(
        tail(get(fnd)),
        format!(
            "42200000_42480000_432B0000_43180000_{:08X}_00000000",
            get(fnd).collapsed_height
        )
        .replace('_', "")
    );
    assert_eq!(
        (get(fnd).left, get(fnd).top, get(fnd).width, get(fnd).height),
        (40.0, 50.0, 171.0, 152.0)
    );
    assert_eq!(get(fnd).state, 0);
    assert_eq!(
        (get(c).left, get(c).top, get(c).height, get(c).state),
        (250.0, 74.0, 113.0, 1)
    );
    assert_eq!(
        tail(get(c)),
        "437A0000429400004303000042E2000000000050".to_owned() + "00000001"
    );
    assert_eq!(
        (get(h).left, get(h).top, get(h).height, get(h).state),
        (310.0, 134.0, 113.0, 2)
    );
    assert!(hex(&get(h).raw).ends_with("00000002787878FF"));
    // The 🔸 u32 and the colour are kept.
    assert_eq!(
        (get(c).collapsed_height, get(c).rgba),
        (0x50, [0x78, 0x78, 0x78, 0xFF])
    );
    // G04: D unchanged, byte for byte.
    assert_eq!(get(d).raw, d_before.raw);
    assert_eq!(
        (get(d).left, get(d).top, get(d).width, get(d).height),
        (280.0, 104.0, 131.0, 111.0)
    );
    // G05: front to back H, C, fnd, D.
    assert_eq!(order(&after), [h, c, fnd, d]);
}

/// SCH-04 §2.6 / T11: a new occurrence goes to order position 1.
#[test]
fn new_occurrence_goes_to_the_front() {
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("A").unwrap()).unwrap();
    let mut ed = Editor::open(&f).unwrap();
    let t = fmp12::schema::tables(&f).unwrap()[0].id;
    let b = ed.add_occurrence(t, "B").unwrap();
    let tos = fmp12::graph::table_occurrences(&reopen(ed.finish().unwrap())).unwrap();
    let nb = tos.iter().find(|x| x.id == b).unwrap();
    assert_eq!((nb.order, nb.collapsed_height, nb.state), (1, 0x50, 0));
    assert_eq!(tos.iter().find(|x| x.id != b).unwrap().order, 2);
}

/// SCH-03 §2.7: a calculation's context (formula node `05` key `04`) and
/// « Pas de calcul si toutes les rubriques de la formule sont vides »
/// (W5 `0020`) round trip; an occurrence of another table is refused.
#[test]
fn calculation_context_and_skip_empty_round_trip() {
    let (mut ed, [c, cto, _, ito]) = shop();
    let other = ed.add_occurrence(c, "D").unwrap();
    let mut spec = FieldSpec::calculated("cx3", DataType::Number, "1");
    // (Read back checked: it means nothing without a field.)
    if let FieldType::Calculated {
        context,
        skip_empty,
        ..
    } = &mut spec.field_type
    {
        *context = Some(other);
        *skip_empty = true;
    }
    let f = ed.add_field(c, &spec).unwrap();
    let mut back = ed.field_spec(c, f).unwrap();
    assert_eq!(back.field_type, spec.field_type);
    // Back to the default occurrence: no context kept.
    if let FieldType::Calculated { context, .. } = &mut back.field_type {
        *context = Some(cto);
    }
    ed.set_field(c, f, &back).unwrap();
    assert!(matches!(
        ed.field_spec(c, f).unwrap().field_type,
        FieldType::Calculated { context: None, .. }
    ));
    // Invoices' occurrence is not one of Clients'.
    if let FieldType::Calculated { context, .. } = &mut back.field_type {
        *context = Some(ito);
    }
    assert!(ed.set_field(c, f, &back).is_err());
    // W5 0020: checked with a field referenced (O36), unchecked (O37),
    // never on a formula without fields.
    let mut on = FieldSpec::calculated("on", DataType::Text, "Name & 1");
    if let FieldType::Calculated { skip_empty, .. } = &mut on.field_type {
        *skip_empty = true;
    }
    ed.add_field(c, &on).unwrap();
    if let FieldType::Calculated { skip_empty, .. } = &mut on.field_type {
        *skip_empty = false;
    }
    on.name = "off".into();
    let off = ed.add_field(c, &on).unwrap();
    assert!(matches!(
        ed.field_spec(c, off).unwrap().field_type,
        FieldType::Calculated {
            skip_empty: false,
            ..
        }
    ));
    let file = reopen(ed.finish().unwrap());
    let tables = fmp12::schema::tables(&file).unwrap();
    let w5 = |name: &str| {
        let x = tables
            .iter()
            .flat_map(|t| t.fields.values())
            .find(|x| x.name == name)
            .unwrap();
        u16::from_be_bytes([x.options[10], x.options[11]])
    };
    assert_eq!(w5("on") & 0x0020, 0x0020);
    assert_eq!(w5("off") & 0x0020, 0);
    assert_eq!(w5("cx3") & 0x0020, 0);
}

/// SCH-04 v1.5 §2.8, V22: occurrence `C` (of `fnd`, related to `fnd` on a
/// field) given table `T2` as « T2 2 »: only the base table bytes of key 2
/// change, key 16 and the name index take the new name, `C` goes to order
/// position 1, the relationships are unchanged. No field-use content is
/// written (SCH-04 v1.7 §2.9: the tables' nodes are dropped instead).
#[test]
fn occurrence_gets_another_base_table() {
    use fmp12::schema_edit::RelationshipSpec;
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
    let mut ed = Editor::open(&f).unwrap();
    let fnd_t = fmp12::schema::tables(&f).unwrap()[0].id;
    let fnd = fmp12::graph::table_occurrences(&f).unwrap()[0].id;
    let k = ed
        .add_field(fnd_t, &FieldSpec::new("k", DataType::Text))
        .unwrap();
    let c = ed.add_occurrence(fnd_t, "C").unwrap();
    ed.add_relationship(&RelationshipSpec::equal(fnd, k, c, k))
        .unwrap();
    let (t2, ..) = ed.add_table("T2").unwrap();
    let q3a = reopen(ed.finish().unwrap());
    let before = fmp12::graph::table_occurrences(&q3a).unwrap();
    let rels = fmp12::graph::relationships(&q3a).unwrap();
    let mut ed = Editor::open(&q3a).unwrap();
    // A taken name is refused, the file unchanged.
    assert!(ed.set_occurrence_table(c, t2, "T2").is_err());
    let mut ed = Editor::open(&q3a).unwrap();
    ed.set_occurrence_table(c, t2, "T2 2").unwrap();
    let q3b = reopen(ed.finish().unwrap());
    let after = fmp12::graph::table_occurrences(&q3b).unwrap();
    let [old, new] = [&before, &after].map(|v| v.iter().find(|o| o.id == c).unwrap().clone());
    // Key 2: `02 01 00 03 02 TTTT`, then the box… unchanged.
    assert_eq!(new.base_table, t2);
    assert_eq!(new.raw.len(), old.raw.len());
    assert_eq!(
        (&new.raw[..5], &new.raw[7..]),
        (&old.raw[..5], &old.raw[7..])
    );
    assert_ne!(new.raw[5..7], old.raw[5..7]);
    assert_eq!(new.name, "T2 2");
    let ed = Editor::open(&q3b).unwrap();
    assert_eq!(ed.occurrence_id("T2 2"), Some(c));
    assert_eq!(ed.occurrence_id("C"), None);
    // Order position 1; the others down one place.
    assert_eq!(new.order, 1);
    let mut orders: Vec<u32> = after.iter().map(|o| o.order).collect();
    orders.sort();
    assert_eq!(orders, (1..=after.len() as u32).collect::<Vec<_>>());
    assert_eq!(fmp12::graph::relationships(&q3b).unwrap(), rels);
    let (old_t, new_t) = (&old.raw[5..7], &new.raw[5..7]);
    assert!(table_uses(&q3b, old_t).is_empty());
    assert!(table_uses(&q3b, new_t).is_empty());
}

/// SCH-04 §2.5 / SCH-05: Specify Table with a FileMaker data source: key 2
/// takes the source (`01 01`) and the other file's table; the box and the
/// rest are kept. Back to the current file, it is `02 01 00 …` again.
#[test]
fn occurrence_of_a_data_source_table() {
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
    let fnd_t = fmp12::schema::tables(&f).unwrap()[0].id;
    let mut b = f.bytes().to_vec();
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let lines = [fmstore::occurrences::SourcePath::parse("file:dsx")];
    let src =
        fmstore::occurrences::add_source(&mut b, "dsx", &lines, who, Default::default()).unwrap();
    let f = f.replaced(b).unwrap();
    let mut ed = Editor::open(&f).unwrap();
    let c = ed.add_occurrence(fnd_t, "C").unwrap();
    let f1 = reopen(ed.finish().unwrap());
    let old = fmp12::graph::table_occurrences(&f1).unwrap();
    let old = old.iter().find(|o| o.id == c).unwrap().clone();
    assert_eq!(old.source(), 0);
    let mut ed = Editor::open(&f1).unwrap();
    ed.set_occurrence_source(c, src, 130, "dsT").unwrap();
    let f2 = reopen(ed.finish().unwrap());
    let new = fmp12::graph::table_occurrences(&f2).unwrap();
    let new = new.iter().find(|o| o.id == c).unwrap().clone();
    assert_eq!(
        (new.source(), new.base_table, new.name.as_str()),
        (src, fmp12::graph::external_id(src, 130), "dsT")
    );
    assert_eq!(&new.raw[..3], &[2, 1, src as u8]);
    assert_eq!(new.raw[3..], {
        let mut t = old.raw[3..].to_vec();
        t[3] = 0x02;
        t
    });
    // A second occurrence of the same table, then deleted: this file's
    // tables are not touched, and that table is not editable here.
    let mut ed = Editor::open(&f2).unwrap();
    let d = ed.add_occurrence(new.base_table, "dsT 2").unwrap();
    assert!(ed.rename_table(new.base_table, "x").is_err());
    assert!(ed.delete_table(new.base_table).is_err());
    let g = reopen(ed.finish().unwrap());
    let tos = fmp12::graph::table_occurrences(&g).unwrap();
    let two = tos.iter().find(|o| o.id == d).unwrap();
    assert_eq!((two.source(), two.base_table), (src, new.base_table));
    let mut ed = Editor::open(&g).unwrap();
    ed.delete_occurrence(d).unwrap();
    ed.delete_occurrence(c).unwrap();
    let g = reopen(ed.finish().unwrap());
    let tos = fmp12::graph::table_occurrences(&g).unwrap();
    assert!(tos.iter().all(|o| o.source() == 0));
    let mut ed = Editor::open(&f2).unwrap();
    ed.set_occurrence_source(c, 0, fnd_t, "C").unwrap();
    let f3 = reopen(ed.finish().unwrap());
    let back = fmp12::graph::table_occurrences(&f3).unwrap();
    let back = back.iter().find(|o| o.id == c).unwrap().clone();
    assert_eq!(back.raw, old.raw);
}

/// The items of the field-use tree `03/11/01/0E`, as stored.
fn field_uses(f: &fmp12::File) -> Vec<(fmstore::tree::ItemKey, Vec<u8>)> {
    let p: Vec<Vec<u8>> = vec![vec![3], vec![0x11], vec![1], vec![0x0E]];
    fmstore::tree::scan_items(f.bytes())
        .unwrap()
        .into_iter()
        .filter(|(k, _)| k.full.starts_with(&p))
        .collect()
}

/// The items of `03/11/01/0E/<table>`.
fn table_uses(f: &fmp12::File, table: &[u8]) -> Vec<(fmstore::tree::ItemKey, Vec<u8>)> {
    let mut v = field_uses(f);
    v.retain(|(k, _)| k.full.get(4).map(Vec::as_slice) == Some(table));
    v
}

/// Path element of table `t` (`80 01` for 129).
fn table_elem(t: u32) -> Vec<u8> {
    (t as u16 - 128 + 0x8000).to_be_bytes().to_vec()
}

/// Path element of occurrence `o` (`D0 00 01` for 129).
fn occ_elem(o: u32) -> Vec<u8> {
    vec![0xD0, 0, (o - 128) as u8]
}

/// A copy of `f` with a field-use node, as FileMaker would have written
/// it, for each table: `0E/<T>/<sub…>` key 5 = `AA BB CC`.
fn with_uses(f: &fmp12::File, nodes: &[Vec<Vec<u8>>]) -> fmp12::File {
    use fmp12::write::{Entry, Item};
    let mut es = fmp12::write::entries(f).unwrap();
    let base: Vec<Vec<u8>> = vec![vec![3], vec![0x11], vec![1], vec![0x0E]];
    for sub in nodes {
        for n in 1..=sub.len() {
            let path = [base.clone(), sub[..n].to_vec()].concat();
            if !es.iter().any(|e| e.path == path && e.item == [0x80]) {
                es.push(Entry {
                    path,
                    item: vec![0x80],
                });
            }
        }
        es.push(Entry {
            path: [base.clone(), sub.clone()].concat(),
            item: fmp12::write::encode(&Item::Kv {
                key: 5,
                data: vec![0xAA, 0xBB, 0xCC],
            }),
        });
    }
    fmp12::write::sort(&mut es);
    reopen(fmp12::write::build(&f.bytes()[..fmp12::SECTOR], &es).unwrap())
}

/// `fnd` (field `k`) with occurrences `C` (related to `fnd` on `k`) and
/// `D`, and a table `T2` whose field has `k`'s id.
fn graph_q3a() -> (fmp12::File, [u32; 4]) {
    use fmp12::schema_edit::RelationshipSpec;
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
    let mut ed = Editor::open(&f).unwrap();
    let fnd_t = fmp12::schema::tables(&f).unwrap()[0].id;
    let fnd = fmp12::graph::table_occurrences(&f).unwrap()[0].id;
    let k = ed
        .add_field(fnd_t, &FieldSpec::new("k", DataType::Text))
        .unwrap();
    let c = ed.add_occurrence(fnd_t, "C").unwrap();
    ed.add_relationship(&RelationshipSpec::equal(fnd, k, c, k))
        .unwrap();
    let d = ed.add_occurrence(fnd_t, "D").unwrap();
    let (t2, ..) = ed.add_table("T2").unwrap();
    let mut x = 0;
    for n in 0..=k {
        x = ed
            .add_field(t2, &FieldSpec::new(&format!("x{n}"), DataType::Text))
            .unwrap();
        if x >= k {
            break;
        }
    }
    assert_eq!(x, k);
    (reopen(ed.finish().unwrap()), [k, c, d, t2])
}

/// [`graph_q3a`] with field-use nodes for `fnd`, `T2`, an unrelated table
/// `80F0` and a table `80F1` that reads through occurrence `C`
/// (`0E/80F1/00/<C>/…`, §2.9). Returns the file and `fnd`'s, `T2`'s
/// elements.
fn q3a_with_uses() -> (fmp12::File, [u32; 4], [Vec<u8>; 2]) {
    let (q3a, ids) = graph_q3a();
    let [k, c, _, t2] = ids;
    let fnd = table_elem(fmp12::schema::tables(&q3a).unwrap()[0].id);
    let t2 = table_elem(t2);
    let f = with_uses(
        &q3a,
        &[
            vec![fnd.clone(), vec![k as u8]],
            vec![t2.clone(), vec![k as u8]],
            vec![vec![0x80, 0xF0], vec![0x7F]],
            vec![vec![0x80, 0xF1], vec![0], occ_elem(c), vec![k as u8]],
        ],
    );
    (f, ids, [fnd, t2])
}

/// SCH-04 v1.7 §2.9: a relationship add, edit or delete drops the nodes of
/// its occurrences' tables and of tables reading through them; the other
/// tables' nodes stay byte-identical. A change of base table (§2.8) drops
/// the old and the new table's.
#[test]
fn relationship_edits_drop_their_tables_uses() {
    use fmp12::schema_edit::RelationshipSpec;
    let (file, [k, c, d, t2], [fnd, t2e]) = q3a_with_uses();
    let other = vec![0x80, 0xF0];
    let reader = vec![0x80, 0xF1];
    assert!(
        [&fnd, &t2e, &other, &reader]
            .iter()
            .all(|t| !table_uses(&file, t).is_empty())
    );
    let kept = |f: &fmp12::File, t: &[u8]| table_uses(f, t) == table_uses(&file, t);

    // Add, then delete `C`–`D` (both of `fnd`).
    let mut ed = Editor::open(&file).unwrap();
    let r = ed
        .add_relationship(&RelationshipSpec::equal(c, k, d, k))
        .unwrap();
    let mid = reopen(ed.finish().unwrap());
    assert!(table_uses(&mid, &fnd).is_empty());
    assert!(table_uses(&mid, &reader).is_empty());
    assert!(kept(&mid, &t2e) && kept(&mid, &other));
    let mut ed = Editor::open(&mid).unwrap();
    ed.delete_relationship(r).unwrap();
    let after = reopen(ed.finish().unwrap());
    assert!(kept(&after, &t2e) && kept(&after, &other));

    // Delete only: the same tables.
    let mut ed = Editor::open(&file).unwrap();
    let r = fmp12::graph::relationships(&file).unwrap()[0].id;
    ed.delete_relationship(r).unwrap();
    let del = reopen(ed.finish().unwrap());
    assert!(table_uses(&del, &fnd).is_empty() && table_uses(&del, &reader).is_empty());
    assert!(kept(&del, &t2e) && kept(&del, &other));

    // §2.8: `C` from `fnd` to `T2`.
    let mut ed = Editor::open(&file).unwrap();
    ed.set_occurrence_table(c, t2, "T2 2").unwrap();
    let q3b = reopen(ed.finish().unwrap());
    assert!(table_uses(&q3b, &fnd).is_empty() && table_uses(&q3b, &t2e).is_empty());
    assert!(table_uses(&q3b, &reader).is_empty());
    assert!(kept(&q3b, &other));

    // Moving a box or renaming an occurrence keeps the whole tree.
    let mut ed = Editor::open(&file).unwrap();
    ed.set_occurrence_box(d, [40.0, 50.0, 171.0, 152.0], 1)
        .unwrap();
    ed.rename_occurrence(c, "C2").unwrap();
    assert_eq!(field_uses(&reopen(ed.finish().unwrap())), field_uses(&file));
}

/// SCH-04 v1.7 §2.9, U02–U04: a field created, a formula changed (to
/// another field, to a related field) or a field deleted drops the table's
/// node and those reading the table through an occurrence; another table's
/// stays byte-identical. A comment edit or a rename keeps the whole tree.
#[test]
fn field_edits_drop_their_table_uses() {
    let (file, [k, c, _, _], [fnd, t2e]) = q3a_with_uses();
    let fnd_t = fmp12::schema::tables(&file).unwrap()[0].id;
    let (other, reader) = (vec![0x80, 0xF0], vec![0x80, 0xF1]);
    let kept = |f: &fmp12::File, t: &[u8]| table_uses(f, t) == table_uses(&file, t);
    let dropped = |f: &fmp12::File| table_uses(f, &fnd).is_empty();

    // U03: `Z` created (`n` and `t` too).
    let mut ed = Editor::open(&file).unwrap();
    for name in ["t", "n"] {
        ed.add_field(fnd_t, &FieldSpec::new(name, DataType::Text))
            .unwrap();
    }
    let z = ed
        .add_field(fnd_t, &FieldSpec::calculated("Z", DataType::Text, "t"))
        .unwrap();
    let u1 = reopen(ed.finish().unwrap());
    assert!(dropped(&u1));
    assert!(kept(&u1, &t2e) && kept(&u1, &other) && kept(&u1, &reader));
    // A tree written as FileMaker would, then each change.
    let u1 = with_uses(
        &u1,
        &[
            vec![fnd.clone(), vec![k as u8]],
            vec![reader.clone(), vec![0], occ_elem(c), vec![k as u8]],
        ],
    );
    for formula in ["n", "C::n"] {
        // U02, U04.
        let mut ed = Editor::open(&u1).unwrap();
        ed.set_field(
            fnd_t,
            z,
            &FieldSpec::calculated("Z", DataType::Text, formula),
        )
        .unwrap();
        let u = reopen(ed.finish().unwrap());
        assert!(dropped(&u), "{formula}");
        assert!(table_uses(&u, &reader).is_empty(), "{formula}");
        assert!(kept(&u, &t2e) && kept(&u, &other), "{formula}");
    }

    // A comment, then a rename: byte-identical.
    let mut ed = Editor::open(&u1).unwrap();
    let mut s = ed.field_spec(fnd_t, k).unwrap();
    s.comment = "edited".into();
    ed.set_field(fnd_t, k, &s).unwrap();
    ed.rename_field(fnd_t, z, "Z2").unwrap();
    assert_eq!(field_uses(&reopen(ed.finish().unwrap())), field_uses(&u1));

    // A type change, a deletion: dropped.
    let mut ed = Editor::open(&u1).unwrap();
    let mut s = ed.field_spec(fnd_t, k).unwrap();
    s.data_type = DataType::Number;
    ed.set_field(fnd_t, k, &s).unwrap();
    assert!(dropped(&reopen(ed.finish().unwrap())));
    let mut ed = Editor::open(&u1).unwrap();
    ed.delete_field(fnd_t, z).unwrap();
    let u = reopen(ed.finish().unwrap());
    assert!(dropped(&u) && table_uses(&u, &reader).is_empty());
    assert!(kept(&u, &t2e) && kept(&u, &other));
}
