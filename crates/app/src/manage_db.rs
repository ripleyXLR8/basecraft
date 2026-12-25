//! File › Manage › Database… (« Gérer la base de données », APP-05):
//! tables, fields and their options, table occurrences and relationships.
//!
//! Every edit goes to a working copy of the file's schema (the file
//! without its records and indexes, [`schema_copy`]): nothing reaches the
//! file before OK, which makes the same edits on the whole file and
//! reloads it through `reload_schema` (records kept) without a question. Annuler
//! asks before dropping the changes. Errors of `fmp12::schema_edit` are
//! shown as alerts with APP-05's messages.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use engine::Database;
use fmp12::graph::{JoinOp, Predicate};
use fmp12::schema::{AutoStamp, DataType, FieldKind, Indexing, SummaryOp};
use fmp12::schema_edit::{
    EditError, Editor, FieldSpec, FieldType, Lookup, NoMatch, RelSide, RelationshipSpec,
};
use fmp12::scripts::SortOrder;

use crate::browse::SortDialog;
use crate::{App, chrome, i18n, wpf};

/// French or English, as FileMaker 26's UI writes it.
fn l(fr: &'static str, en: &'static str) -> &'static str {
    if i18n::french() { fr } else { en }
}

/// French or English, formatted.
fn lf(fr: String, en: String) -> String {
    if i18n::french() { fr } else { en }
}

/// A field type as the Type menu lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ty {
    Text,
    Number,
    Date,
    Time,
    Timestamp,
    Container,
    Calc,
    Summary,
}

const TYPES: [Ty; 8] = [
    Ty::Text,
    Ty::Number,
    Ty::Date,
    Ty::Time,
    Ty::Timestamp,
    Ty::Container,
    Ty::Calc,
    Ty::Summary,
];

impl Ty {
    fn label(self) -> &'static str {
        match self {
            Ty::Text => l("Texte", "Text"),
            Ty::Number => l("Nombre", "Number"),
            Ty::Date => "Date",
            Ty::Time => l("Heure", "Time"),
            Ty::Timestamp => l("Horodatage", "Timestamp"),
            Ty::Container => l("Conteneur", "Container"),
            Ty::Calc => l("Calcul", "Calculation"),
            Ty::Summary => l("Statistique", "Summary"),
        }
    }

    /// APP-05 §2.2: Ctrl+T, N, D, I, M, R, L, S.
    fn key(self) -> egui::Key {
        use egui::Key;
        match self {
            Ty::Text => Key::T,
            Ty::Number => Key::N,
            Ty::Date => Key::D,
            Ty::Time => Key::I,
            Ty::Timestamp => Key::M,
            Ty::Container => Key::R,
            Ty::Calc => Key::L,
            Ty::Summary => Key::S,
        }
    }

    /// Data type of a normal field of this type (Text otherwise).
    fn data(self) -> DataType {
        match self {
            Ty::Number => DataType::Number,
            Ty::Date => DataType::Date,
            Ty::Time => DataType::Time,
            Ty::Timestamp => DataType::Timestamp,
            Ty::Container => DataType::Container,
            _ => DataType::Text,
        }
    }

    fn of_data(d: DataType) -> Ty {
        match d {
            DataType::Number => Ty::Number,
            DataType::Date => Ty::Date,
            DataType::Time => Ty::Time,
            DataType::Timestamp => Ty::Timestamp,
            DataType::Container => Ty::Container,
            _ => Ty::Text,
        }
    }

    fn of(f: &engine::Field) -> Ty {
        match f.kind {
            FieldKind::Calculated => Ty::Calc,
            FieldKind::Summary => Ty::Summary,
            _ => Ty::of_data(f.data_type),
        }
    }
}

/// The Type column: « Calcul - Nombre » for a calculation.
fn type_column(f: &engine::Field) -> String {
    match Ty::of(f) {
        Ty::Calc => format!(
            "{} - {}",
            Ty::Calc.label(),
            Ty::of_data(f.data_type).label()
        ),
        t => t.label().to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    Tables,
    Fields,
    Relationships,
}

/// « Afficher par » (tables have no « type »). 🔸 Custom order is the
/// creation order: there are no handles to reorder yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Creation,
    Name,
    Type,
    Custom,
}

/// What a name check stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    CreateField,
    ModifyField,
    CreateTable,
    RenameTable,
}

/// What to do once the boxes' changes are saved or dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Field(u32),
    Table(u32),
    Tab(Tab),
}

/// A question before an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    DeleteTable(u32),
    DeleteField(u32),
    /// The name is awkward in formulas: continue anyway?
    OddName(Target),
    /// A field becoming Date or Timestamp.
    DateSwitch,
    /// « Enregistrer d'abord les modifications apportées à … ? »
    SaveFirst(Then),
    /// Annuler with changes.
    CancelAll,
}

/// Options for Field: a definition being edited, written on OK.
pub(crate) struct Options {
    /// `None`: a new field, added on OK.
    field: Option<u32>,
    spec: FieldSpec,
    /// Normal field: 0 auto-enter, 1 validation, 2 storage.
    page: u8,
    /// Calculation editor: occurrence and function search.
    to: u32,
    search: String,
    /// The calculation editor's field search.
    find: String,
    /// The auto-enter or validation calculation in Specify Calculation.
    draft: String,
    value_lists: Vec<(u32, String)>,
    /// Entrée automatique's Définir... open: 0 calculation, 1 lookup.
    define: Option<u8>,
    /// The formula's faulty part (characters), selected once the syntax
    /// error's alert is closed (SCH-03 §2.7).
    select: Option<(usize, usize)>,
    /// « Gérer les liens… » picked in the field list's table menu.
    manage_links: bool,
    /// The validation message's formula when it is not a plain text.
    message_formula: Option<String>,
}

/// The operators in the order « Modifier le lien » lists them (SCH-04 §2.3).
const OPERATORS: [JoinOp; 7] = [
    JoinOp::Equal,
    JoinOp::NotEqual,
    JoinOp::Less,
    JoinOp::LessOrEqual,
    JoinOp::Greater,
    JoinOp::GreaterOrEqual,
    JoinOp::Cartesian,
];

/// A relationship with no pair and no option yet.
fn empty_spec(left: u32, right: u32) -> RelationshipSpec {
    RelationshipSpec {
        left,
        right,
        predicates: Vec::new(),
        left_options: RelSide::default(),
        right_options: RelSide::default(),
    }
}

/// A side's sort as the Sort dialog holds it.
fn sort_keys(sort: &[(u32, bool)]) -> Vec<(u32, SortOrder)> {
    sort.iter()
        .map(|(f, d)| {
            let o = if *d {
                SortOrder::Descending
            } else {
                SortOrder::Ascending
            };
            (*f, o)
        })
        .collect()
}

/// « Modifier le lien » (APP-05 §2.4.1): the relationship being edited,
/// written into the working copy on its OK.
pub(crate) struct RelEdit {
    /// `None`: a new relationship, whose tables can be picked.
    id: Option<u32>,
    spec: RelationshipSpec,
    /// The two field lists and the operator.
    lf: u32,
    op: JoinOp,
    rf: u32,
    /// The selected pair.
    sel: Option<usize>,
    /// « Tri » open for side 0 (left) or 1 (right).
    sort: Option<(usize, SortDialog)>,
}

impl RelEdit {
    fn new(id: Option<u32>, spec: RelationshipSpec) -> Self {
        RelEdit {
            id,
            spec,
            lf: 0,
            op: JoinOp::Equal,
            rf: 0,
            sel: None,
            sort: None,
        }
    }

    fn side(&mut self, i: usize) -> &mut RelSide {
        if i == 0 {
            &mut self.spec.left_options
        } else {
            &mut self.spec.right_options
        }
    }

    /// The pair the field lists and the operator show.
    fn pair(&self) -> Predicate {
        Predicate {
            op: self.op,
            left_field: self.lf,
            right_field: self.rf,
        }
    }

    /// *Modifier*: a pair is selected and a field or the operator changed.
    fn can_modify(&self) -> bool {
        self.sel
            .and_then(|i| self.spec.predicates.get(i))
            .is_some_and(|p| *p != self.pair())
    }

    /// « Permettre la création… »: greyed on both sides as soon as a pair
    /// uses another operator than `=`.
    fn can_create(&self) -> bool {
        self.spec.predicates.iter().all(|p| p.op == JoinOp::Equal)
    }

    /// Selecting a pair loads its fields and operator.
    fn select(&mut self, i: usize) {
        if let Some(p) = self.spec.predicates.get(i) {
            (self.lf, self.op, self.rf) = (p.left_field, p.op, p.right_field);
            self.sel = Some(i);
        }
    }

    /// *Ajouter*: appended, even when the same pair is there.
    fn add(&mut self) {
        if self.lf != 0 && self.rf != 0 {
            self.spec.predicates.push(self.pair());
            self.sel = Some(self.spec.predicates.len() - 1);
        }
    }

    fn modify(&mut self) {
        let p = self.pair();
        if let Some(x) = self.sel.and_then(|i| self.spec.predicates.get_mut(i)) {
            *x = p;
        }
    }

    /// *Dupliquer*: a copy appended at the end.
    fn duplicate(&mut self) {
        if let Some(p) = self.sel.and_then(|i| self.spec.predicates.get(i)) {
            self.spec.predicates.push(p.clone());
        }
    }

    /// *Supprimer*: no question.
    fn delete(&mut self) {
        if let Some(i) = self.sel.take()
            && i < self.spec.predicates.len()
        {
            self.spec.predicates.remove(i);
        }
    }
}

/// Manage Database while it is open.
pub(crate) struct Dialog {
    /// The working copy: the schema without the records ([`schema_copy`]).
    file: fmp12::File,
    /// The working copy's database: records as ids only ([`schema_db`]).
    db: Database,
    /// The file OK edits when it is not the open one's (changes not
    /// written yet: the file as Save would write it).
    base: Option<fmp12::File>,
    /// The edits made, made again on the whole file by OK.
    log: Vec<Replay>,
    changed: bool,
    /// Annuler confirmed: close without applying.
    discard: bool,
    /// The insertion point goes to Nom (once, on opening).
    focus_name: bool,
    tab: Tab,
    alert: Option<String>,
    ask: Option<Ask>,
    table_sel: Option<u32>,
    table_name: String,
    table_order: Order,
    /// Fields tab's table.
    table: u32,
    field_sel: Option<u32>,
    order: Order,
    /// Third column: 0 options, 1 comments, 2 advanced.
    column: u8,
    name: String,
    ty: Ty,
    comment: String,
    options: Option<Options>,
    occ_table: u32,
    occ_name: String,
    /// The relationship selected in the list.
    rel_sel: Option<u32>,
    /// « Modifier le lien » while it is open.
    rel_edit: Option<RelEdit>,
    graph: Graph,
    /// « Sélectionner la table » on a double-clicked occurrence: its id,
    /// the name being typed and the base table chosen.
    specify: Option<(u32, String, u32)>,
    /// The data source chosen there (SCH-05; 0: this file).
    specify_source: u32,
    /// Tables whose fields could not be read (none, though the file uses
    /// some: [`unread_tables`]). Edits touching them are refused.
    unread: BTreeSet<u32>,
    /// What the user deleted: OK checks that nothing else went missing.
    deleted: Vec<Gone>,
    /// The calculation dialog left for « Gérer les liens… », back when
    /// Rubriques is shown again.
    parked: Option<Options>,
    /// The last edit's formula error, for its faulty part.
    calc_err: Option<fmp12::calc::CompileError>,
}

/// An edit of the working copy, for OK to make on the whole file.
type Replay = Box<dyn Fn(Editor) -> Result<Editor, EditError>>;

/// The working copy of `file`: the same file without the records of its
/// tables (`[T].[5]`) nor their indexes' entries (`[T].[1].[F].…`), which
/// no schema edit reads: on a large file each edit would rewrite them.
fn schema_copy(file: &fmp12::File) -> Result<fmp12::File, fmp12::Error> {
    let tables: BTreeSet<u32> = fmp12::schema::tables(file)?.iter().map(|t| t.id).collect();
    let mut entries = fmp12::write::entries_to_rewrite(file)?;
    entries.retain(|e| match e.path.as_slice() {
        [t, sub, rest @ ..] if t.len() <= 2 && !rest.is_empty() => {
            let data = fmp12::chunk::path_int(t).is_some_and(|t| tables.contains(&t))
                && (sub[..] == [5] || (sub[..] == [1] && rest.len() > 1));
            !data
        }
        _ => true,
    });
    // Same schema: the copy keeps the file's reading of it, and so does
    // the first edit's editor.
    file.same_schema(fmp12::write::build(
        &file.bytes()[..fmp12::SECTOR],
        &entries,
    )?)
}

/// A copy of `db` whose records are their ids only (the dialog shows and
/// checks how many there are), without containers: neither is cloned.
fn schema_db(db: &mut Database) -> Database {
    let taken: Vec<_> = db
        .tables
        .iter_mut()
        .map(|t| {
            (
                std::mem::take(&mut t.records),
                std::mem::take(&mut t.containers),
            )
        })
        .collect();
    let mut copy = db.clone();
    for ((c, t), (records, containers)) in copy.tables.iter_mut().zip(&mut db.tables).zip(taken) {
        c.records = records
            .iter()
            .map(|r| engine::Record {
                id: r.id,
                ..Default::default()
            })
            .collect::<Vec<_>>()
            .into();
        t.records = records;
        t.containers = containers;
    }
    copy
}

/// What the schema of `file` is (all tables, occurrences, relationships):
/// OK's edits on the whole file must give the working copy's.
fn shape(file: &fmp12::File) -> Result<String, fmp12::Error> {
    let all = fmp12::schema::tables(file)?.iter().map(|t| t.id).collect();
    unread_state(file, &all)
}

/// A deletion the user asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Gone {
    Table(u32),
    Field(u32, u32),
    Occurrence(u32),
    Relationship(u32),
}

/// Tables with no field read although the file uses some of their
/// fields (a relationship or a layout object names one) or holds records
/// of them: their fields could not be read.
fn unread_tables(db: &Database) -> BTreeSet<u32> {
    let base = |to: u32| {
        db.occurrences
            .iter()
            .find(|o| o.id == to)
            .map(|o| o.base_table)
    };
    let mut used: BTreeSet<u32> = db
        .relationships
        .iter()
        .filter(|r| !r.predicates.is_empty())
        .flat_map(|r| [base(r.left), base(r.right)])
        .flatten()
        .collect();
    let objects = db.layouts.iter().flat_map(|l| &l.objects);
    used.extend(objects.filter_map(|o| base((o.field?.0 & 0xFFF) as u32)));
    db.tables
        .iter()
        .filter(|t| t.fields.is_empty() && (used.contains(&t.id) || !t.records.is_empty()))
        .map(|t| t.id)
        .collect()
}

/// What of the unread tables `unread` a file holds: their names and
/// field ids, their occurrences, the relationships of those (read
/// straight from the file, as the edit left it).
fn unread_state(file: &fmp12::File, unread: &BTreeSet<u32>) -> Result<String, fmp12::Error> {
    let tables: Vec<_> = fmp12::schema::tables(file)?
        .into_iter()
        .filter(|t| unread.contains(&t.id))
        .map(|t| (t.id, t.name, t.fields.into_keys().collect::<Vec<_>>()))
        .collect();
    let tos: Vec<_> = fmp12::graph::table_occurrences(file)?
        .into_iter()
        .filter(|o| unread.contains(&o.base_table))
        .map(|o| (o.id, o.name, o.base_table))
        .collect();
    let rels: Vec<_> = fmp12::graph::relationships(file)?
        .into_iter()
        .filter(|r| tos.iter().any(|o| o.0 == r.left || o.0 == r.right))
        .map(|r| (r.id, r.raw))
        .collect();
    Ok(format!("{tables:?}{tos:?}{rels:?}"))
}

fn unread_message(db: &Database, unread: &BTreeSet<u32>) -> String {
    let names: Vec<String> = db
        .tables
        .iter()
        .filter(|t| unread.contains(&t.id))
        .map(|t| format!("« {} »", t.name))
        .collect();
    let names = names.join(", ");
    lf(
        format!(
            "Les rubriques de {names} n'ont pas pu être lues : cette modification n'est pas faite, pour ne pas les perdre."
        ),
        format!(
            "The fields of {names} could not be read: this change is not made, so that they are not lost."
        ),
    )
}

/// What OK would lose that the user did not delete, comparing the file's
/// schema `before` with the dialog's `after`: a table, a field, an
/// occurrence, a relationship or records. `None` when nothing.
fn lost(before: &Database, after: &Database, deleted: &[Gone]) -> Option<String> {
    let gone_table = |t: u32| deleted.contains(&Gone::Table(t));
    let gone_field = |t: u32, f: u32| gone_table(t) || deleted.contains(&Gone::Field(t, f));
    let gone_to = |to: u32| {
        deleted.contains(&Gone::Occurrence(to))
            || before
                .occurrences
                .iter()
                .any(|o| o.id == to && gone_table(o.base_table))
    };
    let gone_key = |to: u32, f: u32| {
        before
            .occurrences
            .iter()
            .find(|o| o.id == to)
            .is_some_and(|o| gone_field(o.base_table, f))
    };
    for t in &before.tables {
        if gone_table(t.id) {
            continue;
        }
        let Some(a) = after.table(t.id) else {
            return Some(format!("« {} »", t.name));
        };
        if a.records.len() != t.records.len() {
            return Some(format!("« {} » ({})", t.name, t.records.len()));
        }
        for f in t.fields.iter().filter(|f| !gone_field(t.id, f.id)) {
            if !a.fields.iter().any(|x| x.id == f.id) {
                return Some(format!("« {}::{} »", t.name, f.name));
            }
        }
    }
    for o in &before.occurrences {
        if !gone_to(o.id) && !after.occurrences.iter().any(|x| x.id == o.id) {
            return Some(format!("« {} »", o.name));
        }
    }
    for r in &before.relationships {
        let dropped = deleted.contains(&Gone::Relationship(r.id))
            || gone_to(r.left)
            || gone_to(r.right)
            || r.predicates
                .iter()
                .any(|p| gone_key(r.left, p.left_field) || gone_key(r.right, p.right_field));
        if !dropped && !after.relationships.iter().any(|x| x.id == r.id) {
            return Some(format!("#{}", r.id));
        }
    }
    None
}

/// `base`, `base 2`, `base 3`… the first not in `used` (any case).
fn unique<'a>(base: &str, used: impl Iterator<Item = &'a str> + Clone) -> String {
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|n| !used.clone().any(|u| u.eq_ignore_ascii_case(n)))
        .unwrap_or_default()
}

pub(crate) fn empty_name_message() -> &'static str {
    l(
        "Vous devez indiquer un nom ne comportant pas plus de 100 caractères pour cet élément.",
        "You must specify a name of no more than 100 characters for this item.",
    )
}

/// An engine error as APP-05 words it; `table`: the Tables tab's (no
/// quoted name).
fn message(e: &EditError, table: bool) -> String {
    match e {
        EditError::Exists(_) if table => l(
            "Ce nom est déjà utilisé. Veuillez indiquer un nom unique.",
            "This name is already in use. Please enter a unique name.",
        )
        .into(),
        EditError::Exists(n) => lf(
            format!("Le nom “{n}” est déjà utilisé. Veuillez indiquer un nom unique."),
            format!("The name “{n}” is already in use. Please enter a unique name."),
        ),
        EditError::Invalid(s) if s == "empty name" => empty_name_message().into(),
        // SCH-03 §2.7: the message alone; the faulty part gets selected.
        EditError::Calc(c) => c.message.clone(),
        e => e.to_string(),
    }
}

fn odd_name_message() -> &'static str {
    l(
        "Le nom sélectionné n'est pas aisément utilisable dans une formule de calcul car il\n\
         • contient : + - * / ^ & = ≠ < > ≤ ≥ ( , ; ) [ ] \" : $ }\n\
         • contient AND, OR, XOR, NOT\n\
         • commence par un chiffre ou un point\n\
         • porte le même nom qu'une fonction, un paramètre ou un mot-clé.\n\
         Continuer quand même ?",
        "The selected name cannot be easily used in a calculation formula because it\n\
         • contains: + - * / ^ & = ≠ < > ≤ ≥ ( , ; ) [ ] \" : $ }\n\
         • contains AND, OR, XOR, NOT\n\
         • begins with a digit or a period\n\
         • has the same name as a function, a parameter or a keyword.\n\
         Continue anyway?",
    )
}

fn date_message() -> &'static str {
    // The product's name in place of FileMaker's (APP-01).
    l(
        "Si la rubrique acquiert le type Date ou Horodatage, BaseCraft étendra les dates partielles au format année à quatre chiffres. Poursuivre malgré tout ?",
        "If the field becomes a Date or Timestamp field, BaseCraft will expand partial dates to four-digit years. Continue anyway?",
    )
}

fn cancel_all_message() -> &'static str {
    l(
        "Souhaitez-vous supprimer TOUTES les modifications apportées dans cette boîte de dialogue aux tables, aux rubriques et aux liens ?",
        "Do you want to discard ALL changes made in this dialog to tables, fields and relationships?",
    )
}

/// APP-05 §2.2: a name awkward in calculation formulas.
pub(crate) fn odd_name(name: &str) -> bool {
    let n = name.trim();
    n.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        || n.contains(|c| "+-*/^&=≠<>≤≥(,;)[]\":$}".contains(c))
        || n.split_whitespace().any(|w| {
            ["and", "or", "xor", "not"]
                .iter()
                .any(|r| w.eq_ignore_ascii_case(r))
        })
        || {
            let (f, g) = fmp12::calc::function_names();
            f.iter().chain(g.iter()).any(|x| x.eq_ignore_ascii_case(n))
        }
}

/// A formula typed in the active locale (and the UI's function names), as
/// the engine reads it.
fn delocalize(s: &mut Option<String>, loc: calc::Locale) {
    if let Some(x) = s {
        *x = calc::parser::delocalize(&crate::fr_names::english(x), loc);
    }
}

/// `text` as a calculation's string literal.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The text of `formula` when it is one string literal ([`quote`]'s
/// inverse).
fn unquote(formula: &str) -> Option<String> {
    let inner = formula.trim().strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            '"' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// The five fields a new table gets (APP-05 §2.3). 🔸 Their options are
/// FileMaker's usual ones (UUID key, creation and modification stamps);
/// their comments are not known.
pub(crate) fn standard_fields() -> Vec<FieldSpec> {
    let mut key = FieldSpec::new(l("Clé primaire", "PrimaryKey"), DataType::Text);
    key.auto_enter.calculation = Some("Get ( UUID )".into());
    key.auto_enter.prohibit_modification = true;
    key.validation.not_empty = true;
    key.validation.unique = true;
    key.validation.always = true;
    key.validation.allow_override = false;
    let stamp = |n: &str, d: DataType, s: AutoStamp| {
        let mut f = FieldSpec::new(n, d);
        f.auto_enter.stamp = Some(s);
        f.auto_enter.prohibit_modification = true;
        f
    };
    vec![
        key,
        stamp(
            l("Horodatage de création", "CreationTimestamp"),
            DataType::Timestamp,
            AutoStamp::CreationTimestamp,
        ),
        stamp(
            l("Créé par", "CreatedBy"),
            DataType::Text,
            AutoStamp::CreationAccountName,
        ),
        stamp(
            l("Horodatage de modification", "ModificationTimestamp"),
            DataType::Timestamp,
            AutoStamp::ModificationTimestamp,
        ),
        stamp(
            l("Modifié par", "ModifiedBy"),
            DataType::Text,
            AutoStamp::ModificationAccountName,
        ),
    ]
}

impl Dialog {
    /// The data sources the working copy's occurrences and « Sélectionner
    /// la table » use.
    pub(crate) fn external_sources(&self) -> impl Iterator<Item = u32> + '_ {
        let picked = self.specify.as_ref().map(|_| self.specify_source);
        let used = self.db.occurrences.iter().map(|o| o.source());
        used.chain(picked)
    }

    /// Gives the working copy the other files opened.
    pub(crate) fn attach_external(
        &mut self,
        files: &engine::ExternalFiles,
    ) -> Result<(), EditError> {
        self.db.attach_external(&mut self.file, files.clone())?;
        if let Some(b) = self.base.as_mut() {
            b.set_external_tables(self.file.external_tables().to_vec());
        }
        Ok(())
    }

    /// Applies `edit` to the working copy; an error becomes the alert.
    /// An edit that changes anything of a table whose fields could not be
    /// read (its name, fields, occurrences or their relationships) is
    /// refused: the working copy stays as it was.
    pub(crate) fn edit<T>(
        &mut self,
        edit: impl Fn(&mut Editor) -> Result<T, EditError> + 'static,
    ) -> Option<T> {
        let table = self.tab == Tab::Tables;
        let r = (|| {
            let mut ed = Editor::open(&self.file)?;
            let v = edit(&mut ed)?;
            let bytes = ed.finish()?;
            if !self.unread.is_empty() {
                let new = self.file.replaced(bytes.clone())?;
                if unread_state(&self.file, &self.unread)? != unread_state(&new, &self.unread)? {
                    return Err(EditError::Invalid(unread_message(&self.db, &self.unread)));
                }
            }
            self.db.reload_schema(&mut self.file, bytes)?;
            Ok(v)
        })();
        match r {
            Ok(v) => {
                self.changed = true;
                self.log.push(Box::new(move |mut ed| {
                    edit(&mut ed)?;
                    Ok(ed)
                }));
                Some(v)
            }
            Err(e) => {
                self.alert = Some(message(&e, table));
                if let EditError::Calc(c) = e {
                    self.calc_err = Some(c);
                }
                None
            }
        }
    }

    /// The engine's answer to an edit, without applying it.
    fn try_edit<T>(&mut self, edit: impl FnOnce(&mut Editor) -> Result<T, EditError>) -> bool {
        let table = self.tab == Tab::Tables;
        let r = Editor::open(&self.file)
            .map_err(EditError::from)
            .and_then(|mut ed| edit(&mut ed));
        if let Err(e) = r {
            self.alert = Some(message(&e, table));
            return false;
        }
        true
    }

    /// The name checks of APP-05 §2.2 before `target`: the 100-character
    /// rule, the engine's (empty, used), then the formula warning.
    fn check_name(&mut self, name: &str, target: Target, warned: bool) -> bool {
        if name.trim().is_empty() || name.chars().count() > 100 {
            self.alert = Some(empty_name_message().into());
            return false;
        }
        let t = self.table;
        let sel_t = self.table_sel.unwrap_or(0);
        let sel_f = self.field_sel.unwrap_or(0);
        let ok = match target {
            Target::CreateField => {
                self.try_edit(|ed| ed.add_field(t, &FieldSpec::new(name, DataType::Text)))
            }
            Target::ModifyField => self.try_edit(|ed| ed.rename_field(t, sel_f, name)),
            Target::CreateTable => self.try_edit(|ed| ed.add_table(name)),
            Target::RenameTable => self.try_edit(|ed| ed.rename_table(sel_t, name)),
        };
        if !ok {
            return false;
        }
        if !warned && odd_name(name) {
            self.ask = Some(Ask::OddName(target));
            return false;
        }
        true
    }

    fn spec(&mut self, f: u32) -> Option<FieldSpec> {
        let t = self.table;
        let r = Editor::open(&self.file)
            .map_err(EditError::from)
            .and_then(|ed| ed.field_spec(t, f));
        r.map_err(|e| self.alert = Some(message(&e, false))).ok()
    }

    /// The occurrence calculations of table `t` start from.
    fn context(&self, t: u32) -> u32 {
        self.db
            .occurrences
            .iter()
            .find(|o| o.base_table == t)
            .map_or(0, |o| o.id)
    }

    fn field(&self, f: u32) -> Option<&engine::Field> {
        self.db
            .tables
            .iter()
            .find(|t| t.id == self.table)
            .and_then(|t| t.fields.iter().find(|x| x.id == f))
    }

    /// Selecting a field fills Nom, Type and Commentaire.
    fn select_field(&mut self, f: u32) {
        let Some(x) = self.field(f) else { return };
        let (name, ty, comment) = (x.name.clone(), Ty::of(x), x.def.comment.clone());
        self.field_sel = Some(f);
        self.name = name;
        self.ty = ty;
        self.comment = comment;
    }

    fn select_table(&mut self, t: u32) {
        if let Some(x) = self.db.tables.iter().find(|x| x.id == t) {
            self.table_sel = Some(t);
            self.table_name = x.name.clone();
        }
    }

    /// Nom, Type or Commentaire differ from the selected field.
    fn field_boxes_changed(&self) -> bool {
        self.field_sel.and_then(|f| self.field(f)).is_some_and(|x| {
            x.name != self.name || Ty::of(x) != self.ty || x.def.comment != self.comment
        })
    }

    fn table_box_changed(&self) -> bool {
        self.table_sel
            .and_then(|t| self.db.tables.iter().find(|x| x.id == t))
            .is_some_and(|x| x.name != self.table_name)
    }

    /// The name changes are about (the selected field or table).
    fn pending(&self) -> Option<String> {
        match self.tab {
            Tab::Fields if self.field_boxes_changed() => self
                .field_sel
                .and_then(|f| self.field(f))
                .map(|x| x.name.clone()),
            Tab::Tables if self.table_box_changed() => self
                .table_sel
                .and_then(|t| self.db.tables.iter().find(|x| x.id == t))
                .map(|x| x.name.clone()),
            _ => None,
        }
    }

    /// Goes to `then`, asking first when the boxes hold changes.
    fn go(&mut self, then: Then) {
        if self.pending().is_some() {
            self.ask = Some(Ask::SaveFirst(then));
        } else {
            self.then(then);
        }
    }

    fn then(&mut self, then: Then) {
        match then {
            Then::Field(f) => self.select_field(f),
            Then::Table(t) => self.select_table(t),
            Then::Tab(t) => {
                // The boxes go back to the selection's values.
                if let Some(f) = self.field_sel {
                    self.select_field(f);
                }
                if let Some(x) = self.table_sel {
                    self.select_table(x);
                }
                self.tab = t;
            }
        }
    }

    /// Créer, Modifier, Dupliquer, Supprimer, Options… enabled (APP-05
    /// §2.2's table).
    pub(crate) fn field_buttons(&self) -> [bool; 5] {
        let sel = self.field_sel.is_some();
        let changed = self.field_boxes_changed();
        [true, sel && changed, sel, sel, sel && !changed]
    }

    fn open_options(&mut self, field: Option<u32>, mut spec: FieldSpec) {
        // Formulas in the UI's language (CAL-01 §2.7); back to English on OK.
        if let FieldType::Calculated { formula, .. } = &mut spec.field_type {
            *formula = crate::fr_names::display(formula);
        }
        if let Some(c) = &mut spec.auto_enter.calculation {
            *c = crate::fr_names::display(c);
        }
        // The message box holds the message's text; a message made by a
        // calculation in FileMaker is shown, and kept, as its formula.
        let mut message_formula = None;
        if let Some(m) = &mut spec.validation.message {
            match unquote(m) {
                Some(text) => *m = text,
                None => message_formula = Some(m.clone()),
            }
        }
        let value_lists = Editor::open(&self.file)
            .map(|ed| {
                ed.value_lists()
                    .into_iter()
                    .map(|v| (v.id, v.name))
                    .collect()
            })
            .unwrap_or_default();
        // The field list starts on the calculation's context.
        let to = match &spec.field_type {
            FieldType::Calculated {
                context: Some(c), ..
            } => *c,
            _ => self.context(self.table),
        };
        self.options = Some(Options {
            field,
            spec,
            page: 0,
            to,
            search: String::new(),
            find: String::new(),
            draft: String::new(),
            value_lists,
            define: None,
            select: None,
            manage_links: false,
            message_formula,
        });
    }

    // ---- tables -------------------------------------------------------

    /// Tables at VIS-22's rectangles (capture pixels from `o`).
    fn tables_tab(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        use wpf::{INK, ROW_INK, at};
        let s = l(
            "Une table constitue un jeu unique d'enregistrements et de rubriques. Un fichier peut contenir plusieurs tables.",
            "A table is a unique set of records and fields. A file can contain multiple tables.",
        );
        wpf::text(ui, o, 32.0, 73.0, s, INK);
        let n = self.db.tables.len();
        let count = lf(
            format!(
                "{n} table{} définie{} dans ce fichier",
                if n > 1 { "s" } else { "" },
                if n > 1 { "s" } else { "" }
            ),
            format!(
                "{n} table{} defined in this file",
                if n > 1 { "s" } else { "" }
            ),
        );
        wpf::text(ui, o, 32.0, 109.0, &count, INK);
        wpf::text_right(ui, o, 554.0, 112.0, l("Afficher par :", "View by:"));
        let orders = [
            (Order::Creation, l("ordre de création", "creation order")),
            (Order::Name, l("nom de table", "table name")),
            (Order::Custom, l("tri personnalisé", "custom order")),
        ];
        let cur = orders
            .iter()
            .find(|x| x.0 == self.table_order)
            .map_or("", |x| x.1);
        let items: Vec<_> = orders
            .iter()
            .map(|&(v, s)| (v, s, v == self.table_order))
            .collect();
        let r = at(o, [559.0, 109.0, 125.0, 21.0]);
        if let Some(v) = wpf::combo(ui, r, "md_table_order", cur, true, &items) {
            self.table_order = v;
        }
        let mut tables: Vec<&engine::Table> = self.db.tables.iter().collect();
        if self.table_order == Order::Name {
            tables.sort_by_key(|t| t.name.to_lowercase());
        }
        // The list: a header, then 20 px rows at a 21 px pitch.
        wpf::list_box(
            ui,
            at(o, [32.0, 135.0, 652.0, 255.0]),
            chrome::rgb(0x828790),
        );
        chrome::region(ui, at(o, [36.0, 137.0, 644.0, 20.0]), "en-tête de colonnes");
        let details = l(
            "Détails/Commentaires (cliquer pour permuter)",
            "Details/Comments (click to toggle)",
        );
        for (x, w, region, title) in [
            (
                36.0,
                135.0,
                l("colonne Nom", "Name column"),
                l("Nom", "Name"),
            ),
            (
                171.0,
                100.0,
                l("colonne Provenance", "Source column"),
                l("Provenance", "Source"),
            ),
            (
                271.0,
                200.0,
                l("colonne Détails/Commentaires", "Details/Comments column"),
                details,
            ),
            (
                471.0,
                207.0,
                l(
                    "colonne Occurrences dans le graphe",
                    "Occurrences in Graph column",
                ),
                l("Occurrences dans le graphe", "Occurrences in Graph"),
            ),
        ] {
            wpf::header_cell(ui, at(o, [x, 137.0, w, 20.0]), region);
            let tw = wpf::width(ui, title).min(w - 6.0);
            wpf::text_in(ui, at(o, [x + 2.0, 139.0, tw, 15.0]), title, title, INK);
        }
        let mut pick = None;
        // A vertical scroll area clips its rows across to its parent's
        // clip only: the list's own edges clip them here.
        let list = at(o, [34.0, 157.0, 648.0, 231.0]);
        let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list));
        rows.set_clip_rect(list.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("md_tables")
            .auto_shrink(false)
            .show(&mut rows, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for t in &tables {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(648.0, 21.0), egui::Sense::hover());
                    let r = r.with_max_y(r.bottom() - 1.0);
                    let o = r.min - egui::vec2(34.0, 157.0);
                    // Selected, the list without the focus (VIS-22).
                    if self.table_sel == Some(t.id) {
                        ui.painter().rect_filled(r, 0.0, chrome::rgb(0xF0F0F0));
                        ui.painter().rect_stroke(
                            r,
                            0.0,
                            egui::Stroke::new(1.0, chrome::rgb(0xCFCFCF)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let mut hit = wpf::row(ui, r, t.id).clicked();
                    wpf::handle(ui, at(o, [38.0, 159.0, 16.0, 16.0]), INK);
                    let n = t.records.len();
                    let details = if self.unread.contains(&t.id) {
                        lf(
                            format!("rubriques illisibles, {n} enregistrements"),
                            format!("fields unreadable, {n} records"),
                        )
                    } else {
                        let f = t.fields.len();
                        lf(
                            format!("{f} rubriques, {n} enregistrements"),
                            format!("{f} fields, {n} records"),
                        )
                    };
                    let tos: Vec<&str> = self
                        .db
                        .occurrences
                        .iter()
                        .filter(|x| x.base_table == t.id)
                        .map(|x| x.name.as_str())
                        .collect();
                    // Each cell cut to its column (« … »).
                    for (x, w, s) in [
                        (56.0, 111.0, t.name.as_str()),
                        (179.0, 88.0, "FileMaker"),
                        (279.0, 188.0, details.as_str()),
                        (479.0, 195.0, &tos.join(", ")),
                    ] {
                        let r = at(o, [x, 159.0, w, 15.0]);
                        hit |= wpf::cell(ui, r, w, s, ROW_INK).clicked();
                    }
                    if hit {
                        pick = Some(t.id);
                    }
                }
            });
        if let Some(t) = pick
            && Some(t) != self.table_sel
        {
            self.go(Then::Table(t));
        }
        let b = |x: f32, y: f32| at(o, [x, y, 75.0, 22.0]);
        wpf::text_right(ui, o, 108.0, 406.0, l("Nom :", "Name:"));
        let r = at(o, [113.0, 402.0, 328.0, 22.0]);
        wpf::text_box(ui, r, &mut self.table_name, l("Nom", "Name"), true);
        // Its text box ends with a space, as on Rubriques (VIS-03).
        let s = l("Commentaire :", "Comment:");
        let w = wpf::width(ui, s) + 3.0;
        wpf::text_in(ui, at(o, [108.0 - w, 439.0, w, 15.0]), s, s, INK);
        // ponytail: tables have no comment in BaseCraft; the box is inert.
        let mut comment = String::new();
        let r = at(o, [113.0, 435.0, 328.0, 22.0]);
        wpf::text_box(ui, r, &mut comment, l("Commentaire", "Comment"), true);
        let sel = self.table_sel;
        if wpf::button(ui, b(447.0, 402.0), l("Créer", "Create"), true, false).clicked() {
            self.create_table(false);
        }
        let modify = sel.is_some() && self.table_box_changed();
        if wpf::button(ui, b(528.0, 402.0), l("Modifier", "Change"), modify, false).clicked() {
            self.rename_table(false);
        }
        if wpf::button(
            ui,
            b(609.0, 402.0),
            l("Supprimer", "Delete"),
            sel.is_some(),
            false,
        )
        .clicked()
            && let Some(t) = sel
        {
            self.ask = Some(Ask::DeleteTable(t));
        }
        if wpf::button(
            ui,
            b(447.0, 435.0),
            l("Copier", "Copy"),
            sel.is_some(),
            false,
        )
        .clicked()
            && let Some(t) = sel
        {
            self.copy(ui.ctx(), fmstore::clipboard::Selection::Tables(&[t]));
        }
        // VIS-03, VIS-22: greyed with nothing to paste.
        let can = crate::fmclip::snippet(None).is_some();
        if wpf::button(ui, b(528.0, 435.0), l("Coller", "Paste"), can, false).clicked() {
            self.paste(fmstore::clipboard::Target::File);
        }
        // ponytail: Importer... is not built: greyed.
        wpf::button(
            ui,
            b(609.0, 435.0),
            l("Importer...", "Import..."),
            false,
            false,
        );
    }

    /// Créer: the table, its occurrence and layout, and the five standard
    /// fields when File Options asks for them.
    fn create_table(&mut self, warned: bool) {
        let name = self.table_name.trim().to_string();
        if !self.check_name(&name, Target::CreateTable, warned) {
            return;
        }
        // APP-02 §2.2: bit `8000` of the file options (on when absent).
        let defaults = fmp12::triggers::file_options(self.file.bytes())
            .ok()
            .flatten()
            .is_none_or(|o| o.flags.default_fields);
        let made = self.edit(move |ed| {
            let (t, _, _) = ed.add_table(&name)?;
            for f in standard_fields().into_iter().filter(|_| defaults) {
                ed.add_field(t, &f)?;
            }
            Ok(t)
        });
        if let Some(t) = made {
            self.select_table(t);
        }
    }

    fn rename_table(&mut self, warned: bool) -> bool {
        let Some(t) = self.table_sel else {
            return false;
        };
        let name = self.table_name.trim().to_string();
        if !self.check_name(&name, Target::RenameTable, warned) {
            return false;
        }
        self.edit(move |ed| ed.rename_table(t, &name)).is_some()
    }

    // ---- fields -------------------------------------------------------

    /// The table's fields in the « Afficher par » order.
    fn listed(&self) -> Vec<&engine::Field> {
        let mut fields: Vec<&engine::Field> = self
            .db
            .tables
            .iter()
            .find(|t| t.id == self.table)
            .map(|t| t.fields.iter().collect())
            .unwrap_or_default();
        match self.order {
            Order::Creation | Order::Custom => fields.sort_by_key(|f| f.id),
            Order::Name => fields.sort_by_key(|f| f.name.to_lowercase()),
            Order::Type => {
                fields.sort_by_key(|f| (TYPES.iter().position(|t| *t == Ty::of(f)), f.id))
            }
        }
        fields
    }

    /// Rubriques at VIS-03's rectangles (capture pixels from `o`).
    fn fields_tab(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        use wpf::{INK, ROW_INK, at};
        let tname = self
            .db
            .tables
            .iter()
            .find(|t| t.id == self.table)
            .map_or(String::new(), |t| t.name.clone());
        let fields = self.listed();
        let n = fields.len();
        let mut pick = None;
        let mut table = self.table;
        let mut column = self.column;
        let mut order = self.order;
        wpf::text(ui, o, 33.0, 82.0, l("Table :", "Table:"), INK);
        let tables: Vec<(u32, &str, bool)> = self
            .db
            .tables
            .iter()
            .map(|t| (t.id, t.name.as_str(), t.id == table))
            .collect();
        let r = at(o, [70.0, 79.0, 142.0, 21.0]);
        if let Some(t) = wpf::combo(ui, r, "md_field_table", &tname, true, &tables) {
            table = t;
        }
        let count = lf(
            format!("{n} rubrique{}", if n > 1 { "s" } else { "" }),
            format!("{n} field{}", if n > 1 { "s" } else { "" }),
        );
        wpf::text(ui, o, 224.0, 82.0, &count, INK);
        wpf::text_right(ui, o, 552.0, 82.0, l("Afficher par :", "View by:"));
        let orders = [
            (Order::Creation, l("ordre de création", "creation order")),
            (Order::Name, l("nom de rubrique", "field name")),
            (Order::Type, l("type de rubrique", "field type")),
            (Order::Custom, l("tri personnalisé", "custom order")),
        ];
        let cur = orders.iter().find(|x| x.0 == order).map_or("", |x| x.1);
        let items: Vec<_> = orders.iter().map(|&(v, s)| (v, s, v == order)).collect();
        let r = at(o, [559.0, 79.0, 125.0, 21.0]);
        if let Some(v) = wpf::combo(ui, r, "md_order", cur, true, &items) {
            order = v;
        }
        // The list: a header, then 20 px rows at a 21 px pitch.
        wpf::list_box(
            ui,
            at(o, [32.0, 107.0, 652.0, 246.0]),
            chrome::rgb(0x828790),
        );
        chrome::region(ui, at(o, [36.0, 109.0, 644.0, 20.0]), "en-tête de colonnes");
        let header = l(
            "Options / Commentaires / Avancé   (cliquer pour permuter)",
            "Options / Comments / Advanced   (click to toggle)",
        );
        for (x, w, region, title) in [
            (
                36.0,
                150.0,
                l("colonne Nom", "Name column"),
                l("Nom", "Name"),
            ),
            (186.0, 165.0, l("colonne Type", "Type column"), "Type"),
            (351.0, 327.0, l("colonne Options", "Options column"), header),
        ] {
            wpf::header_cell(ui, at(o, [x, 109.0, w, 20.0]), region);
            // The third title is a button: 4 px wider than its words.
            let w = wpf::width(ui, title) + if title == header { 4.0 } else { 0.0 };
            let r = at(o, [x + 2.0, 111.0, w, 15.0]);
            if wpf::text_in(ui, r, title, title, INK).clicked() && title == header {
                column = (column + 1) % 3;
            }
        }
        let list = at(o, [34.0, 129.0, 648.0, 222.0]);
        let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list));
        rows.set_clip_rect(list.intersect(ui.clip_rect()));
        if self.unread.contains(&self.table) {
            let s = l(
                "Les rubriques de cette table n'ont pas pu être lues : elle ne peut pas être modifiée.",
                "The fields of this table could not be read: it cannot be changed.",
            );
            wpf::para(&rows, at(o, [40.0, 133.0, 636.0, 30.0]), s);
        }
        egui::ScrollArea::vertical()
            .id_salt("md_fields")
            .auto_shrink(false)
            .show(&mut rows, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for f in &fields {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(648.0, 21.0), egui::Sense::hover());
                    let r = r.with_max_y(r.bottom() - 1.0);
                    let o = r.min - egui::vec2(34.0, 129.0);
                    let on = self.field_sel == Some(f.id);
                    if on {
                        ui.painter().rect_filled(r, 0.0, chrome::rgb(0xCCE8FF));
                    }
                    let mut hit = wpf::row(ui, r, f.id).clicked();
                    wpf::handle(ui, at(o, [38.0, 131.0, 16.0, 16.0]), INK);
                    let r = at(o, [56.0, 131.0, 126.0, 15.0]);
                    hit |= wpf::cell(ui, r, 126.0, &f.name, ROW_INK).clicked();
                    let r = at(o, [194.0, 131.0, 153.0, 15.0]);
                    hit |= wpf::cell(ui, r, 153.0, &type_column(f), ROW_INK).clicked();
                    let third = match column {
                        0 => describe(f, &fields, &self.db),
                        1 => f.def.comment.clone(),
                        _ => advanced(f),
                    };
                    if !third.is_empty() {
                        let r = at(o, [359.0, 131.0, 316.0, 15.0]);
                        hit |= wpf::cell(ui, r, 316.0, &third, ROW_INK).clicked();
                    }
                    if hit {
                        pick = Some(f.id);
                    }
                }
            });
        self.column = column;
        self.order = order;
        if table != self.table {
            self.table = table;
            self.field_sel = None;
            self.name.clear();
            self.comment.clear();
            self.ty = Ty::Text;
        }
        if let Some(f) = pick
            && Some(f) != self.field_sel
        {
            self.go(Then::Field(f));
        }
        // The field's definition: rows 32 px apart, buttons below.
        wpf::text_right(ui, o, 110.0, 369.0, l("Nom :", "Name:"));
        let r = at(o, [114.0, 365.0, 340.0, 22.0]);
        let name = wpf::text_box(
            ui,
            r,
            &mut self.name,
            l("Nom de rubrique", "Field Name"),
            true,
        );
        if std::mem::take(&mut self.focus_name) {
            name.request_focus();
        }
        wpf::text(ui, o, 460.0, 369.0, l("Type :", "Type:"), INK);
        let types: Vec<_> = TYPES
            .iter()
            .map(|&t| (t, t.label(), t == self.ty))
            .collect();
        let r = at(o, [496.0, 366.0, 102.0, 21.0]);
        if let Some(t) = wpf::combo(ui, r, "md_field_type", self.ty.label(), true, &types) {
            self.ty = t;
        }
        // Its text box ends with a space (VIS-03: 3 px wider than the words).
        let s = l("Commentaire :", "Comment:");
        let w = wpf::width(ui, s) + 3.0;
        wpf::text_in(ui, at(o, [111.0 - w, 401.0, w, 15.0]), s, s, INK);
        let r = at(o, [114.0, 397.0, 484.0, 22.0]);
        wpf::text_box(ui, r, &mut self.comment, l("Commentaire", "Comment"), true);
        let [create, modify, duplicate, delete, options] = self.field_buttons();
        let sel = self.field_sel;
        let b = |x: f32, y: f32| at(o, [x, y, 75.0, 22.0]);
        if wpf::button(
            ui,
            b(609.0, 365.0),
            l("Options...", "Options…"),
            options,
            false,
        )
        .clicked()
            && let Some(f) = sel
            && let Some(spec) = self.spec(f)
        {
            self.open_options(Some(f), spec);
        }
        // ponytail: Avancées... is not built: greyed.
        wpf::button(
            ui,
            b(609.0, 397.0),
            l("Avancées...", "Advanced..."),
            false,
            false,
        );
        if wpf::button(ui, b(114.0, 435.0), l("Créer", "Create"), create, true).clicked() {
            self.create_field(false);
        }
        if wpf::button(ui, b(194.0, 435.0), l("Modifier", "Change"), modify, false).clicked() {
            self.modify_field(false, false);
        }
        if wpf::button(
            ui,
            b(274.0, 435.0),
            l("Dupliquer", "Duplicate"),
            duplicate,
            false,
        )
        .clicked()
            && let Some(f) = sel
        {
            self.duplicate_field(f);
        }
        if wpf::button(ui, b(354.0, 435.0), l("Supprimer", "Delete"), delete, false).clicked()
            && let Some(f) = sel
        {
            self.ask = Some(Ask::DeleteField(f));
        }
        if wpf::button(
            ui,
            b(526.0, 435.0),
            l("Copier", "Copy"),
            sel.is_some(),
            false,
        )
        .clicked()
            && let Some(f) = sel
        {
            let table = self.table;
            let ids = [f];
            self.copy(
                ui.ctx(),
                fmstore::clipboard::Selection::Fields { table, ids: &ids },
            );
        }
        // VIS-03, VIS-22: greyed with nothing to paste.
        let can = crate::fmclip::snippet(None).is_some();
        if wpf::button(ui, b(607.0, 435.0), l("Coller", "Paste"), can, false).clicked() {
            self.paste(fmstore::clipboard::Target::Table(self.table));
        }
    }

    /// Copier: the selection of the working copy (edits not yet applied
    /// included) in FileMaker's clipboard format (IO-08).
    fn copy(&mut self, ctx: &egui::Context, sel: fmstore::clipboard::Selection<'_>) {
        if let Err(e) = crate::fmclip::copy(Some(ctx), &self.file, sel) {
            self.alert = Some(e);
        }
    }

    /// Coller: the clipboard's tables or fields into the working copy,
    /// logged for OK to paste again into the whole file. The last field
    /// or table pasted is selected.
    fn paste(&mut self, target: fmstore::clipboard::Target) {
        let Some(xml) = crate::fmclip::snippet(None) else {
            return;
        };
        let db = self.db.clone();
        let paste = move |ed: Editor| -> Result<(Editor, fmstore::clipboard::Pasted), EditError> {
            // The edits after this one may name other files' fields.
            let external = ed.external_tables().to_vec();
            let mut bytes = ed.finish()?;
            let out =
                crate::fmclip::paste(&mut bytes, &xml, target, &db).map_err(EditError::Invalid)?;
            let mut file = fmp12::File::from_bytes(bytes)?;
            file.set_external_tables(external);
            Ok((Editor::open(&file)?, out))
        };
        let r = (|| {
            let (ed, out) = paste(Editor::open(&self.file)?)?;
            let bytes = ed.finish()?;
            if !self.unread.is_empty() {
                let new = self.file.replaced(bytes.clone())?;
                if unread_state(&self.file, &self.unread)? != unread_state(&new, &self.unread)? {
                    return Err(EditError::Invalid(unread_message(&self.db, &self.unread)));
                }
            }
            self.db.reload_schema(&mut self.file, bytes)?;
            Ok(out)
        })();
        match r {
            Ok(out) => {
                self.changed = true;
                self.log
                    .push(Box::new(move |ed| paste(ed).map(|(ed, _)| ed)));
                for (kind, id, _) in &out.created {
                    match kind.as_str() {
                        "Field" => self.select_field(*id),
                        "BaseTable" => self.select_table(*id),
                        _ => {}
                    }
                }
                if !out.skipped.is_empty() {
                    self.alert = Some(out.skipped.join(
                        "
",
                    ));
                }
            }
            Err(e) => self.alert = Some(message(&e, self.tab == Tab::Tables)),
        }
    }

    /// Ctrl+T, N, D, I, M, R, L, S pick the type (Fields tab).
    fn type_keys(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Fields || self.options.is_some() || self.ask.is_some() {
            return;
        }
        for t in TYPES {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, t.key())) {
                self.ty = t;
            }
        }
    }

    /// Créer: a normal field at once, appended and selected (the boxes
    /// keep their values); a calculation or a summary opens its options
    /// first, added on their OK.
    fn create_field(&mut self, warned: bool) {
        let name = self.name.trim().to_string();
        if !self.check_name(&name, Target::CreateField, warned) {
            return;
        }
        let t = self.table;
        let mut spec = FieldSpec::new(&name, self.ty.data());
        spec.comment = self.comment.clone();
        match self.ty {
            Ty::Calc => {
                spec.field_type = FieldType::Calculated {
                    formula: String::new(),
                    stored: true,
                    context: None,
                    skip_empty: true,
                };
                self.open_options(None, spec);
            }
            Ty::Summary => {
                spec.data_type = DataType::Number;
                spec.field_type = FieldType::Summary {
                    op: SummaryOp::Total,
                    field: self.first_field(None),
                    running: false,
                    by: None,
                };
                self.open_options(None, spec);
            }
            _ => {
                if let Some(f) = self.edit(move |ed| ed.add_field(t, &spec)) {
                    self.select_field(f);
                }
            }
        }
    }

    /// The first field of the table but `but` (0 if none).
    fn first_field(&self, but: Option<u32>) -> u32 {
        self.db
            .tables
            .iter()
            .find(|t| t.id == self.table)
            .and_then(|t| t.fields.iter().find(|f| Some(f.id) != but))
            .map_or(0, |f| f.id)
    }

    /// Modifier: the name, type and comment of the selected field. A
    /// field becoming a calculation or a summary gets its options first.
    /// Returns whether it was written.
    fn modify_field(&mut self, warned: bool, date_ok: bool) -> bool {
        let Some(f) = self.field_sel else {
            return false;
        };
        let Some(mut spec) = self.spec(f) else {
            return false;
        };
        let name = self.name.trim().to_string();
        if name != spec.name && !self.check_name(&name, Target::ModifyField, warned) {
            return false;
        }
        let old = self.field(f).map(Ty::of);
        if !date_ok && matches!(self.ty, Ty::Date | Ty::Timestamp) && old != Some(self.ty) {
            self.ask = Some(Ask::DateSwitch);
            return false;
        }
        spec.name = name;
        spec.comment = self.comment.clone();
        let t = self.table;
        match (self.ty, &spec.field_type) {
            (Ty::Calc, FieldType::Calculated { .. }) | (Ty::Summary, FieldType::Summary { .. }) => {
            }
            (Ty::Calc, _) => {
                spec.field_type = FieldType::Calculated {
                    formula: String::new(),
                    stored: true,
                    context: None,
                    skip_empty: true,
                };
                spec.data_type = DataType::Text;
                self.open_options(Some(f), spec);
                return false;
            }
            (Ty::Summary, _) => {
                spec.field_type = FieldType::Summary {
                    op: SummaryOp::Total,
                    field: self.first_field(Some(f)),
                    running: false,
                    by: None,
                };
                spec.data_type = DataType::Number;
                self.open_options(Some(f), spec);
                return false;
            }
            (ty, _) => {
                spec.field_type = FieldType::Normal;
                spec.data_type = ty.data();
            }
        }
        self.edit(move |ed| ed.set_field(t, f, &spec)).is_some()
    }

    /// Dupliquer: « <name> Copie », appended and selected.
    fn duplicate_field(&mut self, f: u32) {
        let Some(mut spec) = self.spec(f) else { return };
        let names: Vec<String> = self
            .db
            .tables
            .iter()
            .find(|t| t.id == self.table)
            .map(|t| t.fields.iter().map(|x| x.name.clone()).collect())
            .unwrap_or_default();
        // 🔸 FileMaker's name when « <name> Copie » is taken.
        spec.name = unique(
            &format!("{} {}", spec.name, l("Copie", "Copy")),
            names.iter().map(String::as_str),
        );
        let t = self.table;
        if let Some(n) = self.edit(move |ed| ed.add_field(t, &spec)) {
            self.select_field(n);
        }
    }

    // ---- relationships --------------------------------------------------

    /// VIS-23: the Liens tab as FileMaker draws it. The graph: each
    /// occurrence a box (header, the key rows its relationships use, the
    /// field list), each relationship a line between the key rows with
    /// its operator box; a click selects a box or a line, a drag moves a
    /// box, a double-click on a line opens « Modifier le lien ». The
    /// toolbar under it adds, duplicates, edits and deletes.
    fn relationships_tab(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        use egui::{Color32, Sense, Stroke, vec2};
        use wpf::{INK, at};
        let rgb = crate::chrome::rgb;
        wpf::para_lines(
            ui,
            at(o, [32.0, 73.0, 650.0, 30.0]),
            l(
                "Le graphe de liens permet d'accéder aux données d'une table depuis une autre. Si un lien est défini entre deux tables (même par l'intermédiaire d'une autre table), les rubriques de l'une sont accessibles depuis l'autre.",
                "The relationships graph lets you work with data from one table in another. When two tables are related (even through another table), the fields of one are available from the other.",
            ),
            l(
                "Le graphe de liens permet d'accéder aux données d'une table depuis une autre. Si un lien est défini entre deux tables (même\npar l'intermédiaire d'une autre table), les rubriques de l'une sont accessibles depuis l'autre.",
                "The relationships graph lets you work with data from one table in another. When two tables are related (even through\nanother table), the fields of one are available from the other.",
            ),
        );
        // The graph: a white area in a dotted frame, its scroll bars inside.
        let frame = at(o, [32.0, 125.0, 652.0, 280.0]);
        let view = at(o, [34.0, 127.0, 631.0, 259.0]);
        {
            let p = ui.painter();
            p.rect_filled(frame, 0.0, Color32::WHITE);
            let f = frame.shrink(0.5);
            p.extend(egui::Shape::dashed_line(
                &[
                    f.left_top(),
                    f.right_top(),
                    f.right_bottom(),
                    f.left_bottom(),
                    f.left_top(),
                ],
                Stroke::new(1.0, INK),
                1.0,
                1.0,
            ));
        }
        let bg = ui.interact(
            frame,
            ui.scope_id().with("md_graph"),
            Sense::click_and_drag(),
        );
        bg.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, l("graphe", "graph")));
        if bg.clicked() {
            self.rel_sel = None;
            self.graph.to_sel = None;
        }
        // Middle button or space held: a drag pans the graph.
        let pan = ui.input(|i| i.pointer.middle_down() || i.key_down(egui::Key::Space));
        let mut scroll = self.graph.scroll;
        if bg.dragged() && pan {
            scroll -= bg.drag_delta();
        }
        let g = ui.new_child(egui::UiBuilder::new().max_rect(view));
        let mut g = g;
        g.set_clip_rect(view.intersect(ui.clip_rect()));
        // The key rows of each occurrence: the fields its relationships use
        // that its table has (SCH-04 v1.5 §2.8: after a change of base
        // table, a field id the new table lacks shows no row).
        let mut keys: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let has = |to: u32, f: u32| {
            self.db
                .table_of(to)
                .is_some_and(|t| t.fields.iter().any(|x| x.id == f))
        };
        for r in &self.db.relationships {
            for p in &r.predicates {
                for (to, f) in [(r.left, p.left_field), (r.right, p.right_field)] {
                    if !has(to, f) {
                        continue;
                    }
                    let k = keys.entry(to).or_default();
                    if !k.contains(&f) {
                        k.push(f);
                    }
                }
            }
        }
        // SCH-04 §2.7: each box as stored (graph points: left, top, width,
        // height of the full box) and its display state; the one being
        // moved or resized as it is now. An occurrence with no size yet
        // (FileMaker lays those out) takes a place three a row.
        let places: BTreeMap<u32, (egui::Rect, u32)> = (self.db.occurrences.iter().enumerate())
            .map(|(i, to)| {
                let stored = if to.width > 0.0 && to.height > 0.0 {
                    egui::Rect::from_min_size(
                        egui::pos2(to.left, to.top),
                        vec2(to.width, to.height),
                    )
                } else {
                    egui::Rect::from_min_size(
                        egui::pos2(22.0 + 188.0 * (i % 3) as f32, 22.0 + 140.0 * (i / 3) as f32),
                        GRAPH_BOX,
                    )
                };
                let r = match self.graph.live {
                    Some((id, r)) if id == to.id => r,
                    _ => stored,
                };
                (to.id, (r, to.state))
            })
            .collect();
        // Front to back (the order index, §2.7); unlisted ones last.
        let mut front: Vec<u32> = self.db.occurrences.iter().map(|o| o.id).collect();
        front.sort_by_key(|id| {
            let o = self.db.occurrences.iter().find(|o| o.id == *id);
            o.map_or(u32::MAX, |o| if o.order == 0 { u32::MAX } else { o.order })
        });
        // What can be scrolled to: the view at the corner and every box
        // with a margin.
        let area = places.values().fold(
            egui::Rect::from_min_size(egui::Pos2::ZERO, view.size()),
            |a, (r, _)| a.union(r.expand(22.0)),
        );
        scroll_bars(ui, o, &mut scroll, area, view.size());
        let clamp = |s: egui::Vec2| {
            s.clamp(
                area.min.to_vec2(),
                (area.max - view.size()).max(area.min).to_vec2(),
            )
        };
        self.graph.scroll = clamp(scroll);
        let mut boxes: BTreeMap<u32, egui::Rect> = BTreeMap::new();
        for (id, (r, state)) in &places {
            let min = frame.min + r.min.to_vec2() - self.graph.scroll;
            let nk = keys.get(id).map_or(0, Vec::len);
            let size = vec2(r.width(), drawn_height(*state, r.height(), nk));
            boxes.insert(*id, egui::Rect::from_min_size(min, size));
        }
        let state = |id: u32| places.get(&id).map_or(0, |p| p.1);
        // The side of each key row's circle: towards its relationship.
        let mut left_circle: BTreeMap<(u32, u32), bool> = BTreeMap::new();
        for r in &self.db.relationships {
            let (Some(a), Some(b)) = (boxes.get(&r.left), boxes.get(&r.right)) else {
                continue;
            };
            let a_left = a.center().x <= b.center().x;
            for p in &r.predicates {
                left_circle.insert((r.left, p.left_field), !a_left);
                left_circle.insert((r.right, p.right_field), a_left);
            }
        }
        let mut drag = None;
        let mut linked = None;
        let pointer = g.ctx().pointer_latest_pos();
        // Each box's key and field ids, in drawing order: the ones its
        // display state shows.
        let rows = |to: u32| -> (Vec<u32>, Vec<u32>) {
            let st = state(to);
            (
                (st < 2)
                    .then(|| keys.get(&to).cloned())
                    .flatten()
                    .unwrap_or_default(),
                self.db
                    .table_of(to)
                    .filter(|_| st == 0)
                    .map(|t| t.fields.iter().map(|x| x.id).collect())
                    .unwrap_or_default(),
            )
        };
        // Each box's field list scrolled within what it can scroll.
        let offs: BTreeMap<u32, f32> = boxes
            .iter()
            .map(|(&id, b)| {
                let (k, f) = rows(id);
                let max = fields_overflow(b.height(), k.len(), f.len());
                let off = self.graph.fields_off.get(&id).copied().unwrap_or(0.0);
                (id, off.clamp(0.0, max))
            })
            .collect();
        // The wheel over a box whose fields overflow scrolls them; over
        // the rest of the graph, the graph.
        let wheel = ui.input(|i| i.smooth_scroll_delta);
        let mut wheeled = None;
        if wheel != egui::Vec2::ZERO
            && let Some(p) = pointer.filter(|_| ui.rect_contains_pointer(view))
        {
            let over = front.iter().copied().find(|id| boxes[id].contains(p));
            wheeled = Some(match over {
                Some(id)
                    if {
                        let (k, f) = rows(id);
                        fields_overflow(boxes[&id].height(), k.len(), f.len()) > 0.0
                    } =>
                {
                    (Some(id), wheel)
                }
                _ => (None, wheel),
            });
        }
        let mut specify = None;
        // SCH-04 §2.7: a box selected, moved, resized or collapsed comes to
        // the front (with its new box and state, written on release).
        let mut to_front = None;
        let mut set_box: Option<(u32, egui::Rect, u32)> = None;
        // Drawn back to front: the front box drawn last, on top.
        for &id in front.iter().rev() {
            let Some(to) = self.db.occurrences.iter().find(|o| o.id == id) else {
                continue;
            };
            let b = boxes[&to.id];
            let off = offs[&to.id];
            let (stored, st) = places[&to.id];
            // Out of sight (scrolled away): not drawn.
            if !b.intersects(view) {
                continue;
            }
            let table = self.db.table_of(to.id);
            let field = |f: u32| table.and_then(|t| t.fields.iter().find(|x| x.id == f));
            let k: Vec<(String, bool)> = keys
                .get(&to.id)
                .into_iter()
                .flatten()
                .filter(|_| st < 2)
                .map(|&f| {
                    (
                        field(f).map_or_else(|| "?".into(), |x| x.name.clone()),
                        left_circle.get(&(to.id, f)).copied().unwrap_or(false),
                    )
                })
                .collect();
            let fields: Vec<(String, bool)> = table
                .filter(|_| st == 0)
                .map(|t| {
                    t.fields
                        .iter()
                        .map(|x| (x.name.clone(), x.kind == FieldKind::Summary))
                        .collect()
                })
                .unwrap_or_default();
            let selected = self.graph.to_sel == Some(to.id);
            let resp = g.interact(
                b,
                g.scope_id().with(("md_to", to.id)),
                Sense::click_and_drag(),
            );
            let name = format!("occurrence {}", to.name);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, &name));
            occurrence_box(&mut g, b, &to.name, &k, &fields, off, selected, st);
            // The button at the top right: 0 → 1 → 2 → 0 (§2.7).
            let toggle = g.interact(
                egui::Rect::from_min_size(b.min + vec2(b.width() - 14.0, 5.0), vec2(10.0, 9.0)),
                g.scope_id().with(("md_to_state", to.id)),
                Sense::click(),
            );
            let tname = format!("{} {}", l("afficher", "display"), to.name);
            toggle.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tname));
            if toggle.clicked() {
                set_box = Some((to.id, stored, (st + 1) % 3));
            }
            // The bottom-right corner resizes a full box.
            let corner = (st == 0).then(|| {
                let r = g.interact(
                    egui::Rect::from_min_size(b.max - vec2(8.0, 8.0), vec2(8.0, 8.0)),
                    g.scope_id().with(("md_to_size", to.id)),
                    Sense::drag(),
                );
                let cname = format!("{} {}", l("redimensionner", "resize"), to.name);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &cname));
                r
            });
            if let Some(c) = &corner {
                if c.dragged() {
                    let size = (stored.size() + c.drag_delta()).max(vec2(60.0, 40.0));
                    self.graph.live = Some((to.id, egui::Rect::from_min_size(stored.min, size)));
                }
                if c.drag_stopped() {
                    set_box = Some((to.id, stored, st));
                }
            }
            let sized = corner.as_ref().is_some_and(|c| c.drag_started());
            if resp.clicked() || resp.drag_started() || toggle.clicked() || sized {
                self.graph.to_sel = Some(to.id);
                self.rel_sel = None;
                to_front = Some(to.id);
            }
            if resp.double_clicked() {
                specify = Some((to.id, to.name.clone(), to.base_table));
            }
            // A drag from a field row draws a link (FileMaker: drag one
            // field onto another); from elsewhere it moves the box; with
            // the middle button or space held it pans the graph.
            if resp.drag_started() && !pan {
                let (k, f) = rows(to.id);
                self.graph.link = g
                    .ctx()
                    .input(|i| i.pointer.press_origin())
                    .and_then(|p| graph_field_at(b, &k, &f, off, p).map(|fid| (to.id, fid, p)));
            }
            let linking = self.graph.link.is_some_and(|l| l.0 == to.id);
            if resp.dragged() && pan {
                self.graph.scroll = clamp(self.graph.scroll - resp.drag_delta());
            } else if resp.dragged() && !linking {
                drag = Some((to.id, stored.translate(resp.drag_delta())));
            }
            if resp.drag_stopped() && !linking && !pan {
                set_box = Some((to.id, stored, st));
            }
            if resp.drag_stopped()
                && let Some((from, ff, _)) = self.graph.link.take()
                && let Some(p) = pointer
            {
                linked = boxes.iter().find_map(|(&id, &bx)| {
                    let (k, f) = rows(id);
                    graph_field_at(bx, &k, &f, offs[&id], p)
                        .filter(|_| id != from)
                        .map(|tf| RelationshipSpec::equal(from, ff, id, tf))
                });
            }
        }
        if let Some((id, r)) = drag {
            self.graph.live = Some((id, r));
        }
        self.graph.fields_off = offs;
        match wheeled {
            Some((Some(id), d)) => {
                let (k, f) = rows(id);
                let max = fields_overflow(boxes[&id].height(), k.len(), f.len());
                let off = self.graph.fields_off.entry(id).or_default();
                *off = (*off - d.y).clamp(0.0, max);
            }
            Some((None, d)) => self.graph.scroll = clamp(self.graph.scroll - d),
            None => {}
        }
        if let Some((to, ..)) = specify {
            self.specify = specify;
            self.specify_source = self
                .db
                .occurrences
                .iter()
                .find(|o| o.id == to)
                .map_or(0, |o| o.source());
        }
        // The link being drawn: a line from the press to the pointer.
        if let (Some((_, _, from)), Some(p)) = (self.graph.link, pointer) {
            g.painter()
                .line_segment([from, p], Stroke::new(1.0, rgb(0x646464)));
        }
        if let Some((id, r, st)) = set_box {
            self.graph.live = None;
            let r = egui::Rect::from_min_size(r.min.round(), r.size().round());
            let frame = [r.left(), r.top(), r.width(), r.height()];
            self.edit(move |ed| ed.set_occurrence_box(id, frame, st));
        } else if let Some(id) = to_front
            && self
                .db
                .occurrences
                .iter()
                .any(|o| o.id == id && o.order != 1)
        {
            self.edit(move |ed| ed.occurrence_to_front(id));
        }
        if let Some(spec) = linked {
            self.edit(move |ed| ed.add_relationship(&spec));
        }
        let to_name = |db: &Database, id: u32| {
            db.occurrences
                .iter()
                .find(|o| o.id == id)
                .map_or_else(|| "?".to_string(), |o| o.name.clone())
        };
        let field_name = |db: &Database, to: u32, f: u32| {
            db.table_of(to)
                .and_then(|t| t.fields.iter().find(|x| x.id == f))
                .map_or_else(|| "?".to_string(), |x| x.name.clone())
        };
        let mut open_rel = None;
        for r in &self.db.relationships {
            let (Some(a), Some(b)) = (boxes.get(&r.left), boxes.get(&r.right)) else {
                continue;
            };
            let Some(first) = r.predicates.first() else {
                continue;
            };
            let row = |to: u32, f: u32| {
                keys.get(&to)
                    .and_then(|k| k.iter().position(|x| *x == f))
                    .unwrap_or(0) as f32
            };
            // A box showing its name only: the line meets its header.
            let y = |bx: egui::Rect, to: u32, f: u32| {
                if state(to) == 2 {
                    bx.top() + 10.5
                } else {
                    bx.top() + 26.5 + 14.0 * row(to, f)
                }
            };
            let ya = y(*a, r.left, first.left_field);
            let yb = y(*b, r.right, first.right_field);
            let (pa, pb) = if a.center().x <= b.center().x {
                (egui::pos2(a.right(), ya), egui::pos2(b.left(), yb))
            } else {
                (egui::pos2(a.left(), ya), egui::pos2(b.right(), yb))
            };
            let text = r
                .predicates
                .iter()
                .map(|p| {
                    format!(
                        "{}::{} {} {}::{}",
                        to_name(&self.db, r.left),
                        field_name(&self.db, r.left, p.left_field),
                        p.op.symbol(),
                        to_name(&self.db, r.right),
                        field_name(&self.db, r.right, p.right_field)
                    )
                })
                .collect::<Vec<_>>()
                .join(l(" et ", " and "));
            let mid = pa + (pb - pa) / 2.0;
            let op = egui::Rect::from_min_size(
                egui::pos2((mid.x - 8.5).floor(), (mid.y - 6.5).floor()),
                vec2(17.0, 13.0),
            );
            let hit = egui::Rect::from_two_pos(pa, pb)
                .expand2(vec2(0.0, 6.0))
                .union(op);
            let resp = g.interact(hit, g.scope_id().with(("md_rel", r.id)), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &text));
            let on = self.rel_sel == Some(r.id);
            let ink = if on { rgb(0x0078D7) } else { rgb(0x646464) };
            // The drawn parts, named as VIS-23 measures them (hover only:
            // the relationship's own area above takes the clicks).
            let part = |rect: egui::Rect, name: &str| {
                let id = g.scope_id().with(("md_rel_part", r.id, name));
                let h = g.interact(rect, id, Sense::hover());
                h.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, name));
            };
            part(
                egui::Rect::from_x_y_ranges(
                    pa.x.min(pb.x)..=pa.x.max(pb.x),
                    pa.y.min(pb.y).floor()..=pa.y.max(pb.y).floor() + 1.0,
                ),
                l("trait de lien", "relationship line"),
            );
            let p = g.painter();
            p.line_segment([pa, pb], Stroke::new(1.0, ink));
            // A crow's foot on a side whose key is not unique (FileMaker
            // shows « many » there).
            for (to, f, end, from) in [
                (r.left, first.left_field, pa, pb),
                (r.right, first.right_field, pb, pa),
            ] {
                let one = self
                    .db
                    .table_of(to)
                    .and_then(|t| t.fields.iter().find(|x| x.id == f))
                    .is_some_and(|x| x.def.auto_serial() || x.def.validation().unique);
                if !one {
                    // Two strokes from 10 px out to 4 px either side of
                    // the line's end (VIS-23: 10 × 9 px).
                    let d = (from - end).normalized();
                    let n = vec2(-d.y, d.x);
                    let foot = end + d * 10.0;
                    for s in [1.0, -1.0] {
                        p.line_segment([foot, end + n * 4.0 * s], Stroke::new(1.0, ink));
                    }
                    part(
                        egui::Rect::from_x_y_ranges(
                            foot.x.min(end.x)..=foot.x.max(end.x),
                            end.y.floor() - 4.0..=end.y.floor() + 5.0,
                        ),
                        l("patte d’oie", "crow's foot"),
                    );
                }
            }
            p.rect_filled(op, 0.0, Color32::WHITE);
            p.rect_stroke(op, 0.0, Stroke::new(1.0, ink), egui::StrokeKind::Inside);
            part(
                op,
                &format!(
                    "« {} » {}",
                    first.op.symbol(),
                    l("du lien", "of the relationship")
                ),
            );
            // Several criteria with one operator show it; mixed ones « × ».
            let same = r.predicates.iter().all(|p| p.op == first.op);
            if same && first.op.symbol() == "=" {
                for dy in [5.0, 8.0] {
                    let y = op.top() + dy + 0.5;
                    p.hline(op.left() + 4.0..=op.left() + 13.0, y, Stroke::new(1.0, INK));
                }
            } else {
                let s = if same { first.op.symbol() } else { "×" };
                p.text(
                    op.center(),
                    egui::Align2::CENTER_CENTER,
                    s,
                    crate::fonts::tahoma(g.ctx(), 11.0),
                    INK,
                );
            }
            if resp.clicked() {
                self.rel_sel = Some(r.id);
                self.graph.to_sel = None;
            }
            if resp.double_clicked() {
                open_rel = Some(r.id);
            }
        }
        // The toolbar: four groups, their buttons 22 px high at y 434.
        for (x, s) in [
            (32.0, l("Tables / Liens", "Tables / Relationships")),
            (215.0, l("Objet", "Object")),
            (359.0, l("Outils", "Tools")),
            (557.0, l("Pages", "Pages")),
        ] {
            wpf::text(ui, o, x, 416.0, s, INK);
        }
        let plain = [rgb(0xDDDDDD), rgb(0x707070)];
        let light = [rgb(0xDDDDDD), rgb(0xD3D3D3)];
        let b = |x: f32, w: f32| at(o, [x, 434.0, w, 22.0]);
        let tables: Vec<(u32, String)> = self
            .db
            .tables
            .iter()
            .map(|t| (t.id, t.name.clone()))
            .collect();
        let add = wpf::tool_button(
            ui,
            b(32.0, 30.0),
            l("Ajouter une table", "Add Table"),
            !tables.is_empty(),
            plain,
            |p, r, i| graph_icon(p, r, i, Icon::AddTable),
        );
        let mut picked = None;
        egui::Popup::menu(&add).show(|ui| {
            for (id, name) in &tables {
                if ui.button(name).clicked() {
                    picked = Some(*id);
                }
            }
        });
        if let Some(t) = picked {
            self.occ_table = t;
            let base = tables
                .iter()
                .find(|x| x.0 == t)
                .map_or("", |x| x.1.as_str());
            self.occ_name = unique(base, self.db.occurrences.iter().map(|o| o.name.as_str()));
            self.add_occurrence();
        }
        let any = !self.db.occurrences.is_empty();
        if wpf::tool_button(
            ui,
            b(65.0, 30.0),
            l("Ajouter un lien", "Add Relationship"),
            any,
            plain,
            |p, r, i| graph_icon(p, r, i, Icon::AddLink),
        )
        .clicked()
        {
            self.new_relationship();
        }
        let to_sel = self.graph.to_sel.filter(|t| boxes.contains_key(t));
        if wpf::tool_button(
            ui,
            b(98.0, 30.0),
            l("Dupliquer", "Duplicate"),
            to_sel.is_some(),
            plain,
            |p, r, i| graph_icon(p, r, i, Icon::Duplicate),
        )
        .clicked()
            && let Some(to) = to_sel.and_then(|t| self.db.occurrences.iter().find(|o| o.id == t))
        {
            self.occ_table = to.base_table;
            self.occ_name = unique(
                &to.name,
                self.db.occurrences.iter().map(|o| o.name.as_str()),
            );
            self.add_occurrence();
        }
        if wpf::tool_button(
            ui,
            b(131.0, 30.0),
            l("Modifier", "Edit Relationship"),
            self.rel_sel.is_some(),
            plain,
            |p, r, i| graph_icon(p, r, i, Icon::Edit),
        )
        .clicked()
        {
            open_rel = self.rel_sel;
        }
        if wpf::tool_button(
            ui,
            b(164.0, 30.0),
            l("Supprimer", "Delete"),
            self.rel_sel.is_some() || to_sel.is_some(),
            plain,
            |p, r, i| graph_icon(p, r, i, Icon::Delete),
        )
        .clicked()
        {
            if let Some(r) = self.rel_sel.take() {
                if self.edit(move |ed| ed.delete_relationship(r)).is_some() {
                    self.deleted.push(Gone::Relationship(r));
                }
            } else if let Some(t) = to_sel {
                self.graph.to_sel = None;
                if self.edit(move |ed| ed.delete_occurrence(t)).is_some() {
                    self.deleted.push(Gone::Occurrence(t));
                }
            }
        }
        // ponytail: aligning and colouring need several boxes selected and
        // a colour per box; greyed, as FileMaker shows them here.
        for (x, name, icon) in [
            (213.0, l("Aligner à gauche", "Align Left"), Icon::Align(0)),
            (236.0, l("Aligner à droite", "Align Right"), Icon::Align(1)),
            (258.0, l("Placer en haut", "Align Top"), Icon::Align(2)),
            (281.0, l("Placer en bas", "Align Bottom"), Icon::Align(3)),
        ] {
            wpf::tool_button(ui, b(x, 21.0), name, false, plain, |p, r, i| {
                graph_icon(p, r, i, icon)
            });
        }
        wpf::tool_button(
            ui,
            b(311.0, 36.0),
            l("Couleur", "Color"),
            false,
            plain,
            |p, r, i| graph_icon(p, r, i, Icon::Colour),
        );
        // ponytail: the text-note tool, zoom, fit and the page tools are
        // drawn but do nothing yet (the graph shows at 100 %).
        let blue = [rgb(0xDDDDDD), rgb(0x0000FF)];
        for (x, name, look, on, icon) in [
            (
                357.0,
                l("Mode Pointeur", "Pointer Mode"),
                blue,
                true,
                Icon::Pointer,
            ),
            (
                378.0,
                l("Mode Remarque texte", "Text Note Mode"),
                light,
                true,
                Icon::Note,
            ),
            (
                399.0,
                l("Agrandir", "Zoom In"),
                light,
                true,
                Icon::Zoom(true),
            ),
            (
                420.0,
                l("Réduire", "Zoom Out"),
                light,
                true,
                Icon::Zoom(false),
            ),
            (
                444.0,
                l("Aligner pour ajuster", "Zoom to Fit"),
                plain,
                true,
                Icon::Fit,
            ),
            (
                468.0,
                l("Table de couleurs", "Color Table"),
                plain,
                false,
                Icon::Align(4),
            ),
            (
                557.0,
                l("Guides de page", "Page Guides"),
                plain,
                true,
                Icon::Pages,
            ),
            (
                581.0,
                l("Mise en page", "Page Setup"),
                plain,
                true,
                Icon::PageSetup,
            ),
        ] {
            wpf::tool_button(ui, b(x, 21.0), name, on, look, |p, r, i| {
                graph_icon(p, r, i, icon)
            });
        }
        // SCH-04 §2.7: the zoom is not stored; the dialog opens at 100 %.
        // ponytail: the zoom is kept for the session but the graph is
        // drawn at 100 %; scale the boxes and lines when it is applied.
        let zoom = self.graph.zoom.get_or_insert_with(|| "100".into());
        wpf::text_box(ui, b(492.0, 36.0), zoom, "Zoom", true);
        wpf::text(ui, o, 533.0, 437.0, "%", INK);
        if let Some(r) = open_rel {
            self.open_relationship(r);
        }
    }

    /// « <table> 2 » (the next free number).
    fn occurrence_name(&self) -> String {
        let base = self
            .db
            .tables
            .iter()
            .find(|x| x.id == self.occ_table)
            .map_or(String::new(), |x| x.name.clone());
        let used = self.db.occurrences.iter().map(|o| o.name.as_str());
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|n| !used.clone().any(|u| u.eq_ignore_ascii_case(n)))
            .unwrap_or_default()
    }

    fn add_occurrence(&mut self) {
        let t = self.occ_table;
        let name = match self.occ_name.trim() {
            "" => self.occurrence_name(),
            n => n.to_string(),
        };
        if self.edit(move |ed| ed.add_occurrence(t, &name)).is_some() {
            self.occ_name = self.occurrence_name();
        }
    }

    /// VIS-21: « Modifier le lien » on the first relationship.
    #[cfg(test)]
    pub(crate) fn open_first_relationship(&mut self) {
        if let Some(r) = self.db.relationships.first() {
            self.open_relationship(r.id);
        }
    }

    /// VIS-41: the Rubriques tab on table `name`.
    #[cfg(test)]
    pub(crate) fn show_table(&mut self, name: &str) {
        if let Some(t) = self.db.tables.iter().find(|t| t.name == name) {
            self.table = t.id;
            self.field_sel = None;
        }
    }

    /// « Modifier le lien » for a new relationship.
    fn new_relationship(&mut self) {
        let mut tos = self.db.occurrences.iter().map(|o| o.id);
        let left = tos.next().unwrap_or(0);
        let right = tos.next().unwrap_or(left);
        self.rel_edit = Some(RelEdit::new(None, empty_spec(left, right)));
    }

    /// « Modifier le lien » on relationship `id`: its tables are fixed.
    fn open_relationship(&mut self, id: u32) {
        let spec = Editor::open(&self.file)
            .map_err(EditError::from)
            .and_then(|ed| ed.relationship_spec(id));
        match spec {
            Ok(s) => {
                // Its first pair selected (VIS-21).
                let mut e = RelEdit::new(Some(id), s);
                e.select(0);
                self.rel_edit = Some(e);
            }
            Err(e) => self.alert = Some(message(&e, false)),
        }
    }

    /// « Modifier le lien » and its « Tri »; OK writes the relationship
    /// into the working copy, without a message. Each is its own titled
    /// dialog window, its OK / Annuler pinned under a scrolling body.
    fn relationship_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.rel_edit.take() else {
            return;
        };
        let db = &self.db;
        let to_name = |id: u32| {
            db.occurrences
                .iter()
                .find(|o| o.id == id)
                .map_or_else(|| "<inconnu>".to_string(), |o| o.name.clone())
        };
        let fields = |to: u32| -> Vec<(u32, String)> {
            db.table_of(to)
                .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
                .unwrap_or_default()
        };
        let field_name = |to: u32, f: u32| {
            fields(to)
                .into_iter()
                .find(|x| x.0 == f)
                // SCH-04 v1.6 §2.8 (V23): a match field the occurrence's
                // table does not have.
                .map_or_else(|| l("<inconnu>", "<unknown>").to_string(), |x| x.1)
        };
        let mut done = None;
        let title = l("Modifier le lien", "Edit Relationship");
        let shut = wpf::dialog(ctx, "md_rel_edit", title, REL_SIZE, |ui| {
            // VIS-21: every control at the sheet's rectangle.
            use chrome::rgb;
            use wpf::{INK, ROW_INK, at};
            let o = wpf::origin(ui);
            let p = ui.painter().clone();
            let fr = i18n::french();
            let intro = l(
                "Un lien définit le jeu d'enregistrements liés concordants d'une table pour chaque enregistrement d'une autre table. Indiquez la paire de rubriques désirée pour trouver les enregistrements. Pour créer des liens complexes, utilisez d’autres paires.",
                "A relationship defines the set of matching related records in one table for each record in another table. Specify the pair of fields used to find the records. Use more pairs for complex relationships.",
            );
            let shown = if fr {
                "Un lien définit le jeu d'enregistrements liés concordants d'une table pour chaque enregistrement d'une autre\ntable. Indiquez la paire de rubriques désirée pour trouver les enregistrements. Pour créer des liens complexes,\nutilisez d’autres paires."
            } else {
                intro
            };
            wpf::para_lines(ui, at(o, [8.0, 39.0, 571.0, 45.0]), intro, shown);
            let (left, right) = (e.spec.left, e.spec.right);
            let mut tos = [left, right];
            // (The operator first: the two Table menus are the last drop-downs.)
            let ops: Vec<(JoinOp, &str, bool)> = OPERATORS
                .iter()
                .map(|&op| (op, op.symbol(), op == e.op))
                .collect();
            let r = at(o, [255.0, 157.0, 61.0, 21.0]);
            if let Some(op) = wpf::combo(ui, r, "md_rel_op", e.op.symbol(), true, &ops) {
                e.op = op;
            }
            // The tables and their field lists (rows 20 px, names 12 px in).
            let lists = [(8.0, 242.0, rgb(0xB7D9ED)), (321.0, 282.0, rgb(0x828790))];
            for (i, (x, w, border)) in lists.into_iter().enumerate() {
                wpf::text(ui, o, [8.0, 320.0][i], 99.0, l("Table :", "Table:"), INK);
                let items: Vec<(u32, &str, bool)> = db
                    .occurrences
                    .iter()
                    .map(|oc| (oc.id, oc.name.as_str(), oc.id == tos[i]))
                    .collect();
                let r = at(o, [[53.0, 366.0][i], 95.0, [198.0, 237.0][i], 21.0]);
                let id = format!("md_rel_to{i}");
                if let Some(v) = wpf::combo(ui, r, &id, &to_name(tos[i]), e.id.is_none(), &items) {
                    tos[i] = v;
                }
                wpf::list_box(ui, at(o, [x, 121.0, w, 136.0]), border);
                let fs: Vec<_> = db
                    .table_of(tos[i])
                    .map(|t| {
                        t.fields
                            .iter()
                            .map(|f| (f.id, f.name.clone(), f.kind == FieldKind::Summary))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut child = ui.new_child(
                    egui::UiBuilder::new().max_rect(at(o, [x + 1.0, 122.0, w - 2.0, 134.0])),
                );
                let sel = if i == 0 { e.lf } else { e.rf };
                let mut pick = None;
                egui::ScrollArea::vertical()
                    .id_salt(("md_rel_fields", i))
                    .auto_shrink(false)
                    .show(&mut child, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        ui.add_space(1.0);
                        for (id, n, off) in &fs {
                            let (rr, _) = ui.allocate_exact_size(
                                egui::vec2(w - 2.0, 20.0),
                                egui::Sense::hover(),
                            );
                            let o = rr.min - egui::vec2(x + 1.0, 123.0);
                            let hl = at(o, [x + 2.0, 123.0, w - 4.0, 19.0]);
                            if *id == sel {
                                // The left list has the focus.
                                let (fill, line) = if i == 0 {
                                    (rgb(0xDCF5FE), rgb(0x98DDFB))
                                } else {
                                    (rgb(0xEFEFEF), rgb(0xCFCFCF))
                                };
                                let p = ui.painter();
                                p.rect_filled(hl, 0.0, fill);
                                p.rect_stroke(
                                    hl,
                                    0.0,
                                    egui::Stroke::new(1.0, line),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            // A summary field cannot be matched: greyed.
                            let ink = if *off { rgb(0x6D6D6D) } else { ROW_INK };
                            let tr =
                                at(o, [x + 12.0, 125.0, wpf::width(ui, n).min(w - 20.0), 15.0]);
                            let hits = [
                                wpf::row(ui, hl, ("md_rel_field", i, *id)),
                                wpf::text_in(ui, tr, n, n, ink),
                            ];
                            if !off && hits.iter().any(|h| h.clicked()) {
                                pick = Some(*id);
                            }
                        }
                    });
                if let Some(f) = pick {
                    *(if i == 0 { &mut e.lf } else { &mut e.rf }) = f;
                }
            }
            if tos != [left, right] {
                // 🔸 Another table drops the pairs and sorts of the old one.
                e = RelEdit::new(None, empty_spec(tos[0], tos[1]));
            }
            // The pairs: their buttons, column titles and list.
            let b = |x: f32, y: f32| at(o, [x, y, 75.0, 22.0]);
            if wpf::button(ui, b(448.0, 265.0), l("Ajouter", "Add"), true, false).clicked() {
                e.add();
            }
            if wpf::button(
                ui,
                b(528.0, 265.0),
                l("Modifier", "Change"),
                e.can_modify(),
                false,
            )
            .clicked()
            {
                e.modify();
            }
            let sel = e.sel.is_some();
            if wpf::button(ui, b(448.0, 403.0), l("Dupliquer", "Duplicate"), sel, false).clicked() {
                e.duplicate();
            }
            if wpf::button(ui, b(528.0, 403.0), l("Supprimer", "Delete"), sel, false).clicked() {
                e.delete();
            }
            let (ln, rn) = (to_name(left), to_name(right));
            wpf::text_in(ui, at(o, [65.0, 289.0, 214.0, 16.0]), &ln, &ln, INK);
            wpf::text_in(ui, at(o, [304.0, 289.0, 274.0, 16.0]), &rn, &rn, INK);
            wpf::list_box(ui, at(o, [8.0, 308.0, 595.0, 87.0]), rgb(0x828790));
            let mut child =
                ui.new_child(egui::UiBuilder::new().max_rect(at(o, [9.0, 309.0, 593.0, 85.0])));
            let mut pick = None;
            egui::ScrollArea::vertical()
                .id_salt("md_rel_pairs")
                .auto_shrink(false)
                .show(&mut child, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(1.0);
                    for (i, pr) in e.spec.predicates.iter().enumerate() {
                        let (rr, _) =
                            ui.allocate_exact_size(egui::vec2(593.0, 20.0), egui::Sense::hover());
                        let o = rr.min - egui::vec2(9.0, 310.0);
                        let hl = at(o, [10.0, 310.0, 591.0, 19.0]);
                        if e.sel == Some(i) {
                            let p = ui.painter();
                            p.rect_filled(hl, 0.0, rgb(0xEFEFEF));
                            p.rect_stroke(
                                hl,
                                0.0,
                                egui::Stroke::new(1.0, rgb(0xCFCFCF)),
                                egui::StrokeKind::Inside,
                            );
                        }
                        let lname = format!(
                            "{}{}",
                            if i == 0 { "" } else { l("ET ", "AND ") },
                            field_name(left, pr.left_field)
                        );
                        let rname = field_name(right, pr.right_field);
                        let text = format!("{lname} {} {rname}", pr.op.symbol());
                        let row = wpf::row(ui, hl, ("md_rel_pair", i));
                        row.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::accesskit::Role::Row,
                                true,
                                e.sel == Some(i),
                                &text,
                            )
                        });
                        let w = |s: &str| wpf::width(ui, s);
                        let hits = [
                            row,
                            wpf::text_in(
                                ui,
                                at(o, [70.0, 312.0, w(&lname).min(210.0), 15.0]),
                                &lname,
                                &lname,
                                ROW_INK,
                            ),
                            wpf::text_in(
                                ui,
                                at(o, [288.0, 312.0, 14.0, 15.0]),
                                pr.op.symbol(),
                                pr.op.symbol(),
                                ROW_INK,
                            ),
                            wpf::text_in(
                                ui,
                                at(o, [310.0, 312.0, w(&rname).min(280.0), 15.0]),
                                &rname,
                                &rname,
                                ROW_INK,
                            ),
                        ];
                        if hits.iter().any(|h| h.clicked()) {
                            pick = Some(i);
                        }
                    }
                });
            if let Some(i) = pick {
                e.select(i);
            }
            // The options, a column per table, each under its title and line.
            let create_ok = e.can_create();
            let mut open_sort = None;
            for (i, (x, line)) in [(8.0, 275.0), (321.0, 280.0)].into_iter().enumerate() {
                let name = to_name([left, right][i]);
                wpf::text_in(
                    ui,
                    at(o, [x, 430.0, [290.0, 282.0][i], 16.0]),
                    &name,
                    &name,
                    INK,
                );
                p.rect_filled(at(o, [x, 448.0, line, 1.0]), 0.0, rgb(0xA0A0A0));
                let s = e.side(i);
                let create = l(
                    "Permettre la création d'enregistrements via ce lien",
                    "Allow creation of records in this table via this relationship",
                );
                let shown = if fr {
                    "Permettre la création d'enregistrements via ce\nlien"
                } else {
                    create
                };
                let r = at(o, [x, 459.0, 280.0, 29.0]);
                wpf::check_lines(ui, r, create, shown, &mut s.create, create_ok);
                let delete = l(
                    "Supprimer les enreg. liés de cette table quand un enreg. est supprimé de l'autre table",
                    "Delete related records in this table when a record is deleted in the other table",
                );
                let shown = if fr {
                    "Supprimer les enreg. liés de cette table quand un\nenreg. est supprimé de l'autre table"
                } else {
                    delete
                };
                let r = at(o, [x, 493.0, 280.0, 29.0]);
                wpf::check_lines(ui, r, delete, shown, &mut s.delete, true);
                let mut on = !s.sort.is_empty();
                let sort = l("Trier les enregistrements", "Sort records");
                // (WPF's box is wider than its caption: 163 px.)
                let r = at(o, [x, 527.0, 163.0, 15.0]);
                if wpf::check_in(ui, r, sort, true, &mut on, true).clicked() {
                    if on {
                        // Opens « Tri » at once; cancelled, the box stays unchecked.
                        open_sort = Some((i, Vec::new()));
                    } else {
                        s.sort.clear();
                    }
                }
                let define = l("Définir...", "Specify...");
                if wpf::button(ui, b([206.0, 528.0][i], 523.0), define, on, false).clicked() {
                    open_sort = Some((i, sort_keys(&s.sort)));
                }
            }
            if let Some((i, order)) = open_sort {
                e.sort = Some((i, SortDialog::new(order)));
            }
            let ok = wpf::button(
                ui,
                b(448.0, 555.0),
                "OK",
                !e.spec.predicates.is_empty(),
                true,
            )
            .clicked();
            let cancel =
                wpf::button(ui, b(528.0, 555.0), l("Annuler", "Cancel"), true, false).clicked();
            done = (ok || cancel).then_some(ok);
            // « Tri » over « Modifier le lien » (nested in its window).
            if let Some((i, mut st)) = e.sort.take() {
                let to = if i == 0 { e.spec.left } else { e.spec.right };
                let mut closed = None;
                let list = fields(to);
                let table = db.table_of(to);
                let greyed = crate::browse::summary_fields(table.map(|t| t.fields.as_slice()));
                let name = |k: u32| {
                    list.iter()
                        .find(|f| f.0 == k)
                        .map_or(String::new(), |f| f.1.clone())
                };
                let source = lf(
                    format!("Table active (“{}”)", table.map_or("", |t| &t.name)),
                    format!("Current Table (“{}”)", table.map_or("", |t| &t.name)),
                );
                // VIS-43: VIS-08's dialog, from a relationship.
                let shut =
                    wpf::dialog(ui.ctx(), "md_rel_sort", l("Tri", "Sort"), SORT_SIZE, |ui| {
                        // ponytail: no value lists: RelSide keeps (field,
                        // descending); a value-list order needs SortKey to carry it.
                        let end = crate::browse::sort_body(
                            ui,
                            &mut st,
                            &list,
                            &greyed,
                            &name,
                            &[],
                            &[(true, source.clone())],
                            0,
                            true,
                        );
                        closed = end.map(|e| matches!(e, crate::browse::SortEnd::Sort));
                    });
                match closed.or(shut.then_some(false)) {
                    None => e.sort = Some((i, st)),
                    Some(false) => {}
                    Some(true) => {
                        e.side(i).sort = st
                            .order
                            .iter()
                            .map(|(f, o)| (*f, *o == SortOrder::Descending))
                            .collect();
                    }
                }
            }
        });
        if shut {
            done = Some(false);
        }
        match done {
            None => self.rel_edit = Some(e),
            Some(false) => {}
            Some(true) => {
                if !e.can_create() {
                    e.spec.left_options.create = false;
                    e.spec.right_options.create = false;
                }
                let spec = e.spec.clone();
                let written = match e.id {
                    None => self.edit(move |ed| ed.add_relationship(&spec)).is_some(),
                    Some(id) => self
                        .edit(move |ed| ed.set_relationship(id, &spec))
                        .is_some(),
                };
                if !written {
                    self.rel_edit = Some(e);
                }
            }
        }
    }

    // ---- secondary dialogs ----------------------------------------------

    /// The question's title, text and buttons (the last one goes ahead).
    fn ask_text(&self, ask: Ask) -> (Option<&'static str>, String, Vec<&'static str>) {
        let cancel = l("Annuler", "Cancel");
        let delete = l("Supprimer", "Delete");
        match ask {
            Ask::DeleteTable(_) => (
                Some(l("Supprimer des tables", "Delete Tables")),
                l(
                    "Souhaitez-vous supprimer définitivement la(les) 1 table(s) FileMaker sélectionnée(s) ainsi que toutes les rubriques et données d'enregistrement associées?",
                    "Are you sure you want to permanently delete the 1 selected FileMaker table(s) and all their fields and record data?",
                )
                .into(),
                vec![cancel, delete],
            ),
            Ask::DeleteField(_) => (
                None,
                l(
                    "Souhaitez-vous supprimer définitivement la(les) 1 rubrique(s) sélectionnée(s) ainsi que TOUTES les données de rubriques associées?",
                    "Are you sure you want to permanently delete the 1 selected field(s) and ALL their field data?",
                )
                .into(),
                vec![cancel, delete],
            ),
            Ask::OddName(_) => (None, odd_name_message().into(), vec![cancel, "OK"]),
            Ask::DateSwitch => (None, date_message().into(), vec![cancel, "OK"]),
            Ask::SaveFirst(_) => (
                None,
                {
                    let n = self.pending().unwrap_or_default();
                    lf(
                        format!("Enregistrer d'abord les modifications apportées à “{n}” ?"),
                        format!("Save changes to “{n}” first?"),
                    )
                },
                vec![
                    l("Ne pas enregistrer", "Don't Save"),
                    l("Enregistrer", "Save"),
                    cancel,
                ],
            ),
            Ask::CancelAll => (None, cancel_all_message().into(), vec![cancel, delete]),
        }
    }

    /// SCH-04 v1.5 §2.8, « Sélectionner la table » on a double-clicked
    /// occurrence: the text, *Source de données* (this file, then each
    /// FileMaker data source of the file, SCH-05), the tables of the chosen
    /// file (the base table selected), *Nom*. Picking another table puts
    /// its name, made unique, in *Nom*. OK gives the occurrence that source,
    /// table and name in the working copy
    /// ([`Editor::set_occurrence_source`]), or renames it.
    fn specify_dialog(&mut self, ctx: &egui::Context, file: &str) {
        let Some((to, mut name, mut table)) = self.specify.take() else {
            return;
        };
        let before = self.db.occurrences.iter().find(|o| o.id == to);
        let base = before.map_or(0, |o| o.base_table);
        let was = before.map_or(0, |o| o.source());
        let mut source = self.specify_source;
        let sources: Vec<(u32, String)> = fmstore::occurrences::read_sources(self.file.bytes())
            .unwrap_or_default()
            .into_values()
            .map(|s| (s.id, s.name))
            .collect();
        // Another file's, once `external_ui.rs` has opened it.
        let of = match source {
            0 => Some(&self.db),
            s => self.db.external.get(&s).and_then(|x| x.as_deref().ok()),
        };
        let tables: Vec<(u32, String)> = of
            .iter()
            .flat_map(|db| &db.tables)
            .map(|t| (t.id, t.name.clone()))
            .collect();
        let mut answer = None;
        egui::Modal::new(egui::Id::NULL.with("md_specify")).show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.set_max_width(420.0);
            ui.heading(l("Sélectionner la table", "Specify Table"));
            ui.label(l(
                "Sélectionnez une table à inclure dans le graphique à partir de ce fichier ou d'une autre source de données. La même table peut être incluse plusieurs fois.",
                "Select a table to include in the graph from this file or another data source. The same table can be included more than once.",
            ));
            ui.horizontal(|ui| {
                let label = ui.label(l("Source de données :", "Data Source:"));
                let current = lf(
                    format!("Fichier actif (\"{file}\")"),
                    format!("Current File (\"{file}\")"),
                );
                let shown = match source {
                    0 => current.clone(),
                    s => sources
                        .iter()
                        .find(|x| x.0 == s)
                        .map_or(String::new(), |x| x.1.clone()),
                };
                egui::ComboBox::from_id_salt("md_specify_source")
                    .selected_text(&shown)
                    .show_ui(ui, |ui| {
                        // SCH-05 v1.5 §2.6: this file, a separator, the
                        // file's sources, then the three commands. 🔸 What
                        // these open over Manage Database is not specified
                        // (and would edit the file under its working
                        // copy): listed greyed.
                        let items = std::iter::once((0, current.as_str()))
                            .chain(sources.iter().map(|(id, n)| (*id, n.as_str())));
                        for (i, (id, n)) in items.enumerate() {
                            if i == 1 {
                                ui.separator();
                            }
                            if ui.selectable_label(source == id, n).clicked() && source != id {
                                source = id;
                                table = 0;
                            }
                        }
                        if sources.is_empty() {
                            ui.separator();
                        }
                        for (fr, en) in [
                            ("Ajouter source de données FileMaker...", "Add FileMaker Data Source..."),
                            ("Ajouter source de données ODBC...", "Add ODBC Data Source..."),
                            ("Gérer les sources de données...", "Manage Data Sources..."),
                        ] {
                            ui.add_enabled(false, egui::Button::selectable(false, l(fr, en)));
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        ui.set_min_width(320.0);
                        for (id, n) in &tables {
                            let r = ui.add(egui::Button::selectable(table == *id, n));
                            if r.clicked() && table != *id {
                                table = *id;
                                name = self.unique_occurrence_name(n, to);
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                let label = ui.label(l("Nom :", "Name:"));
                let r = ui
                    .add(egui::TextEdit::singleline(&mut name).desired_width(240.0))
                    .labelled_by(label.id);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    answer = Some(true);
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(table != 0, egui::Button::new("OK")).clicked() {
                    answer = Some(true);
                }
                if ui.button(l("Annuler", "Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        self.specify_source = source;
        match answer {
            Some(true) if table != 0 => {
                let n = name.trim().to_string();
                let same = before.is_some_and(|o| o.name == n);
                let done = if table != base || source != was {
                    self.edit(move |ed| ed.set_occurrence_source(to, source, table, &n))
                } else if !same {
                    self.edit(move |ed| ed.rename_occurrence(to, &n))
                } else {
                    Some(())
                };
                if done.is_none() {
                    self.specify = Some((to, name, table));
                }
            }
            Some(false) => {}
            _ => self.specify = Some((to, name, table)),
        }
    }

    /// `base`, else « `base` 2 », « `base` 3 »…: the first name no other
    /// occurrence than `to` has (SCH-04 v1.5 §2.8, « T2 2 »).
    fn unique_occurrence_name(&self, base: &str, to: u32) -> String {
        let taken = |n: &str| {
            self.db
                .occurrences
                .iter()
                .any(|o| o.id != to && o.name.eq_ignore_ascii_case(n))
        };
        std::iter::once(base.to_string())
            .chain((2..).map(|i| format!("{base} {i}")))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }

    fn ask_dialog(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ask else { return };
        let (title, text, buttons) = self.ask_text(ask);
        let mut answer = None;
        egui::Modal::new(egui::Id::NULL.with("md_ask")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            if let Some(t) = title {
                ui.heading(t);
            }
            ui.label(text);
            if let Ask::DeleteTable(_) = ask {
                // ponytail: the engine always deletes the table's
                // occurrences; FileMaker can keep them (unchecked there).
                let mut on = true;
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(
                        &mut on,
                        l(
                            "Supprimer également les occurrences de ces tables dans le graphique",
                            "Also delete occurrences of these tables in the graph",
                        ),
                    ),
                );
            }
            ui.horizontal(|ui| {
                for (i, b) in buttons.iter().enumerate() {
                    if ui.button(*b).clicked() {
                        answer = Some(i);
                    }
                }
            });
        });
        let Some(i) = answer else { return };
        self.ask = None;
        let go = i + 1 == buttons.len();
        match ask {
            Ask::SaveFirst(then) => match i {
                0 => self.then(then),
                2 => {}
                _ => {
                    let saved = match self.tab {
                        Tab::Fields => self.modify_field(false, false),
                        _ => self.rename_table(false),
                    };
                    if saved {
                        self.then(then);
                    }
                }
            },
            _ if !go => {}
            Ask::DeleteTable(t) => {
                if self.edit(move |ed| ed.delete_table(t)).is_some() {
                    self.deleted.push(Gone::Table(t));
                    let first = self.db.tables.first().map_or(0, |x| x.id);
                    self.table_sel = None;
                    self.table_name.clear();
                    if first != 0 {
                        self.select_table(first);
                    }
                    if self.table == t {
                        self.table = first;
                        self.field_sel = None;
                    }
                }
            }
            Ask::DeleteField(f) => {
                let list: Vec<u32> = self.listed().iter().map(|x| x.id).collect();
                let before = list
                    .iter()
                    .position(|x| *x == f)
                    .and_then(|i| i.checked_sub(1).map(|i| list[i]))
                    .or_else(|| list.iter().copied().find(|x| *x != f));
                let t = self.table;
                if self.edit(move |ed| ed.delete_field(t, f)).is_some() {
                    self.deleted.push(Gone::Field(t, f));
                    self.field_sel = None;
                    self.name.clear();
                    self.comment.clear();
                    if let Some(b) = before {
                        self.select_field(b);
                    }
                }
            }
            Ask::OddName(Target::CreateField) => self.create_field(true),
            Ask::OddName(Target::ModifyField) => {
                self.modify_field(true, false);
            }
            Ask::OddName(Target::CreateTable) => self.create_table(true),
            Ask::OddName(Target::RenameTable) => {
                self.rename_table(true);
            }
            Ask::DateSwitch => {
                self.modify_field(true, true);
            }
            Ask::CancelAll => self.discard = true,
        }
    }

    /// Options for Field; OK writes the definition into the working copy.
    fn options_dialog(&mut self, ctx: &egui::Context) {
        if self.options.is_none() && self.tab == Tab::Fields {
            self.options = self.parked.take();
        }
        let Some(mut o) = self.options.take() else {
            return;
        };
        let mut done = None;
        let normal = matches!(o.spec.field_type, FieldType::Normal);
        let calc = matches!(o.spec.field_type, FieldType::Calculated { .. });
        let title = if calc {
            lf(
                format!("Calcul “{}”", o.spec.name),
                format!("Specify Calculation “{}”", o.spec.name),
            )
        } else if !normal {
            lf(
                format!(
                    "Options pour la rubrique de type Statistique \"{}\"",
                    o.spec.name
                ),
                format!("Options for Summary Field “{}”", o.spec.name),
            )
        } else {
            lf(
                format!("Options de la rubrique “{}”", o.spec.name),
                format!("Options for Field “{}”", o.spec.name),
            )
        };
        // VIS-04: 454 × 505 px; VIS-13: 890 × 421 px; VIS-41: 553 × 360 px.
        let size = if normal {
            [454.0, 505.0]
        } else if calc {
            [890.0, 421.0]
        } else {
            [553.0, 360.0]
        };
        let (db, table, alert) = (&self.db, self.table, &mut self.alert);
        let shut = wpf::dialog(ctx, "md_options", &title, size, |ui| {
            let o_ = wpf::origin(ui);
            let page = wpf::at(o_, [11.0, 61.0, 434.0, 428.0]);
            if normal {
                let names = [
                    l("Entrée automatique", "Auto-Enter"),
                    "Validation",
                    l("Autres options", "Storage"),
                    "Furigana",
                ];
                wpf::tab_captions(ui, o_, 13.0, 41.0, &names, o.page.into());
                if let Some(i) = wpf::tabs(ui, o_, 13.0, 41.0, &names, o.page.into(), page) {
                    o.page = i as u8;
                }
                match o.page {
                    0 => auto_enter_page(ui, o_, &mut o, db, table),
                    1 => validation_page(ui, o_, &mut o, db, table),
                    2 => storage_page(ui, o_, &mut o.spec),
                    // ponytail: no Japanese text, nothing to set.
                    _ => {}
                }
            } else if calc {
                // (A 33 px title bar over this one.)
                let oc = ui.max_rect().min - egui::vec2(1.0, 33.0);
                if alert.is_none()
                    && let Some(sel) = o.select.take()
                {
                    ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with(CALC_SELECT), sel));
                }
                calc_page(ui, oc, &mut o, db, table);
            } else {
                summary_page(ui, o_, &mut o, db, table);
            }
            let (w, h) = (size[0], size[1]);
            // VIS-13: 60 px wide, 10 px apart; else 75 px, 5 px apart.
            let (bw, ok_x, cancel_x, y) = if calc {
                (60.0, 750.0, 820.0, 393.0)
            } else if !normal {
                // VIS-41: 79 px wide.
                (79.0, 380.0, 464.0, 328.0)
            } else {
                (75.0, w - 165.0, w - 85.0, h - 32.0)
            };
            let b = |x: f32| {
                egui::Rect::from_min_size(
                    ui.max_rect().min + egui::vec2(x, y),
                    egui::vec2(bw, 22.0),
                )
            };
            if wpf::button(ui, b(ok_x), "OK", true, !calc).clicked() {
                done = Some(true);
            }
            if wpf::button(ui, b(cancel_x), l("Annuler", "Cancel"), true, false).clicked() {
                done = Some(false);
            }
            alert_dialog(alert, ui.ctx());
        });
        if shut {
            done = Some(false);
        }
        if std::mem::take(&mut o.manage_links) {
            // « Gérer les liens… »: the graph, the dialog back with Rubriques.
            self.parked = Some(o);
            self.tab = Tab::Relationships;
            return;
        }
        match done {
            None => self.options = Some(o),
            Some(false) => {}
            Some(true) => {
                let loc = self.db.active_locale();
                let mut spec = o.spec.clone();
                // Positions in the compiled text back to the typed one.
                let mut map = Vec::new();
                if let FieldType::Calculated { formula, .. } = &mut spec.field_type {
                    let (en, m) = crate::fr_names::english_map(formula);
                    map = m;
                    *formula = calc::parser::delocalize(&en, loc);
                }
                delocalize(&mut spec.auto_enter.calculation, loc);
                delocalize(&mut spec.validation.calculation, loc);
                // The typed message is text: a calculation of one string.
                match &mut spec.validation.message {
                    Some(m) if Some(&*m) != o.message_formula.as_ref() => *m = quote(m),
                    m => delocalize(m, loc),
                }
                let t = self.table;
                let written = match o.field {
                    None => self.edit(move |ed| ed.add_field(t, &spec)),
                    Some(f) => self.edit(move |ed| ed.set_field(t, f, &spec)).map(|_| f),
                };
                if written.is_none()
                    && calc
                    && let Some(e) = self.calc_err.take()
                {
                    // The first error stops the check: its part is selected.
                    let n = match &o.spec.field_type {
                        FieldType::Calculated { formula, .. } => formula.chars().count(),
                        _ => 0,
                    };
                    let src = |i: usize| map.get(i).copied().unwrap_or(n);
                    let a = src(e.at);
                    let b = if e.len == 0 { a } else { src(e.at + e.len) };
                    o.select = Some((a, b.max(a)));
                }
                self.calc_err = None;
                match written {
                    Some(f) => self.select_field(f),
                    None => self.options = Some(o),
                }
            }
        }
    }
}
/// An occurrence box of the relationships graph (VIS-23: 131 × 113 px).
const GRAPH_BOX: egui::Vec2 = egui::vec2(131.0, 113.0);

/// Height of a box drawn in display state `state` (SCH-04 §2.7) whose
/// full box is `h` points high, with `keys` key rows: the full box (2 px
/// more than stored, VIS-23's 113 for 111), the header and key rows, or
/// the header only, each with the 6 px bottom.
fn drawn_height(state: u32, h: f32, keys: usize) -> f32 {
    match state {
        0 => h + 2.0,
        1 => 26.0 + 14.0 * keys as f32,
        _ => 26.0,
    }
}

/// The relationships graph's view state, in memory only: the box being
/// moved or resized (graph points; its stored box and state are written
/// when the mouse is released, SCH-04 §2.7), the scroll offset (🔸 the
/// spec says nothing of it), each box's field list scroll, the occurrence
/// selected and the zoom typed (not stored: 100 % on opening).
#[derive(Default)]
pub(crate) struct Graph {
    live: Option<(u32, egui::Rect)>,
    zoom: Option<String>,
    /// The graph's corner seen at the view's top left.
    scroll: egui::Vec2,
    /// Each box's field list scrolled by (px).
    fields_off: BTreeMap<u32, f32>,
    to_sel: Option<u32>,
    /// A link being drawn: from occurrence, field, and the press point.
    link: Option<(u32, u32, egui::Pos2)>,
}

/// How far a box `h` px high can scroll its field list: its rows (13 px
/// each) past the white area under the key rows and the grey band.
fn fields_overflow(h: f32, keys: usize, fields: usize) -> f32 {
    (13.0 * fields as f32 + 4.0 - (h - 33.0 - 14.0 * keys as f32)).max(0.0)
}

/// The field row of an occurrence box `b` under `p`: a key row (20 px
/// down, 14 px each) or a field row (13 px each, under the grey band,
/// the list scrolled by `off`).
fn graph_field_at(
    b: egui::Rect,
    keys: &[u32],
    fields: &[u32],
    off: f32,
    p: egui::Pos2,
) -> Option<u32> {
    if !b.contains(p) {
        return None;
    }
    let y = p.y - b.top();
    let kn = keys.len() as f32;
    if (20.0..20.0 + 14.0 * kn).contains(&y) {
        return keys.get(((y - 20.0) / 14.0) as usize).copied();
    }
    let body = 20.0 + 14.0 * kn + 8.0;
    if (body..b.height() - 6.0).contains(&y) {
        return fields.get(((y - body + off) / 13.0) as usize).copied();
    }
    None
}

/// The graph's scroll bars, 17 px inside its frame (`o`: the sheet's
/// origin): arrows step 20 px, the thumb drags; `area` is what can be
/// seen (graph space), `view` the visible size.
fn scroll_bars(
    ui: &egui::Ui,
    o: egui::Pos2,
    scroll: &mut egui::Vec2,
    area: egui::Rect,
    view: egui::Vec2,
) {
    use egui::{Sense, vec2};
    let bg = crate::chrome::rgb(0xF0F0F0);
    let ink = crate::chrome::rgb(0xA4A4A4);
    let p = ui.painter();
    p.rect_filled(wpf::at(o, [665.0, 386.0, 17.0, 17.0]), 0.0, bg);
    let tri = |c: egui::Pos2, d: egui::Vec2| {
        let n = vec2(-d.y, d.x);
        p.add(egui::Shape::convex_polygon(
            vec![c + d * 2.0, c - d * 2.0 + n * 3.5, c - d * 2.0 - n * 3.5],
            ink,
            egui::Stroke::NONE,
        ));
    };
    for (axis, track, names) in [
        (
            1,
            wpf::at(o, [665.0, 127.0, 17.0, 259.0]),
            [
                l("défiler vers le haut", "scroll up"),
                l("défiler vers le bas", "scroll down"),
                l("curseur vertical", "vertical thumb"),
            ],
        ),
        (
            0,
            wpf::at(o, [34.0, 386.0, 631.0, 17.0]),
            [
                l("défiler vers la gauche", "scroll left"),
                l("défiler vers la droite", "scroll right"),
                l("curseur horizontal", "horizontal thumb"),
            ],
        ),
    ] {
        p.rect_filled(track, 0.0, bg);
        let dir = if axis == 1 {
            vec2(0.0, 1.0)
        } else {
            vec2(1.0, 0.0)
        };
        let len = track.size()[axis];
        let (lo, hi) = (area.min[axis], area.max[axis] - view[axis]);
        for (i, (at, step)) in [(0.0, -20.0_f32), (len - 17.0, 20.0)]
            .into_iter()
            .enumerate()
        {
            let r = egui::Rect::from_min_size(track.min + dir * at, vec2(17.0, 17.0));
            tri(r.center(), dir * step.signum());
            let id = ui.scope_id().with(("md_graph_arrow", axis, i));
            let resp = ui.interact(r, id, Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, names[i]));
            if resp.clicked() {
                scroll[axis] = (scroll[axis] + step).clamp(lo, hi);
            }
        }
        // The thumb: only when there is more than the view to see.
        let inner = len - 34.0;
        let range = hi - lo;
        if range < 0.5 {
            continue;
        }
        let size = (inner * view[axis] / (range + view[axis])).max(17.0);
        let at = 17.0 + (scroll[axis] - lo) / range * (inner - size);
        let mut r = egui::Rect::from_min_size(track.min + dir * at, vec2(17.0, 17.0));
        r.max[axis] = r.min[axis] + size;
        let r = r.shrink2(dir.yx() * 4.0 + dir);
        p.rect_filled(r, 0.0, crate::chrome::rgb(0xCDCDCD));
        let resp = ui.interact(
            r,
            ui.scope_id().with(("md_graph_thumb", axis)),
            Sense::drag(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, names[2]));
        if resp.dragged() {
            let d = resp.drag_delta()[axis] * range / (inner - size).max(1.0);
            scroll[axis] = (scroll[axis] + d).clamp(lo, hi);
        }
    }
}

/// `s` in the graph's font (the installed Tahoma, 11 px) from `x`, its
/// baseline at `y`, cut with « … » to `max` px; a label named `s` over
/// its ink and `with` (the header's arrow), as the sheet measures the
/// graph's text.
fn graph_text(
    ui: &egui::Ui,
    x: f32,
    y: f32,
    s: &str,
    ink: egui::Color32,
    with: Option<egui::Rect>,
    max: f32,
) {
    let font = crate::fonts::tahoma(ui.ctx(), 11.0);
    // Whole-pixel advances, no kerning: GDI's hinted Tahoma.
    let layout = |s: &str| {
        let mut job = egui::text::LayoutJob::default();
        ui.ctx().fonts_mut(|f| {
            let mut buf = [0; 4];
            for c in s.chars() {
                let adv = f.glyph_width(&font, c);
                let fmt = egui::TextFormat {
                    font_id: font.clone(),
                    color: ink,
                    extra_letter_spacing: adv.round() - adv,
                    ..Default::default()
                };
                job.append(c.encode_utf8(&mut buf), 0.0, fmt);
            }
        });
        ui.painter().layout_job(job)
    };
    let mut g = layout(s);
    let mut cut = s.to_owned();
    while g.size().x > max && cut.pop().is_some() {
        g = layout(&format!("{}…", cut.trim_end()));
    }
    let base = g
        .rows
        .first()
        .and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y))
        .unwrap_or(g.size().y);
    let top_left = egui::pos2(x, (y - base).round());
    let mut r = with.unwrap_or(egui::Rect::NOTHING);
    for row in &g.rows {
        for gl in &row.row.glyphs {
            if !gl.uv_rect.is_nothing() {
                let m = top_left + row.pos.to_vec2() + gl.pos.to_vec2() + gl.uv_rect.offset;
                r = r.union(egui::Rect::from_min_size(m.round(), gl.uv_rect.size));
            }
        }
    }
    ui.painter().galley(top_left, g, ink);
    // Only what is seen: a box scrolled half out of the graph.
    let r = r.intersect(ui.clip_rect());
    if r.is_positive() {
        let id = ui.scope_id().with(("md_graph_text", s, x as i32, y as i32));
        let resp = ui.interact(r, id, egui::Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, s));
        crate::fonts::note(ui.ctx(), resp.id, "Tahoma", 11.0);
    }
}

/// An occurrence's box at `b` (VIS-23 §4, 131 × 113 by default): the
/// grey header with its ↗ and display button (« − » when the box shows
/// its name only, `state` 2), the key rows (`keys`: name, circle on the
/// left), a grey band, then the fields (name, summary: grey).
#[allow(clippy::too_many_arguments)]
fn occurrence_box(
    ui: &mut egui::Ui,
    b: egui::Rect,
    name: &str,
    keys: &[(String, bool)],
    fields: &[(String, bool)],
    off: f32,
    selected: bool,
    state: u32,
) {
    use egui::{Color32, Stroke, vec2};
    let rgb = crate::chrome::rgb;
    let (w, h) = (b.width(), b.height());
    let p = &ui.painter().clone();
    let x = |dx: f32, dy: f32, w: f32, h: f32| {
        egui::Rect::from_min_size(b.min + vec2(dx, dy), vec2(w, h))
    };
    let line = |r: egui::Rect, c: u32| p.rect_filled(r, 0.0, rgb(c));
    p.rect_filled(b, 4.0, rgb(0xC9C9C9));
    wpf::gradient(p, x(3.0, 0.0, w - 6.0, 6.0), rgb(0xE4E4E4), rgb(0xD0D0D0));
    line(x(0.0, 4.0, 1.0, h - 8.0), 0xD7D7D7);
    line(x(2.0, 5.0, 1.0, h - 11.0), 0xD0D0D0);
    line(x(w - 3.0, 5.0, 1.0, h - 11.0), 0xBFBFBF);
    line(x(w - 2.0, 5.0, 1.0, h - 11.0), 0xB5B5B5);
    line(x(w - 1.0, 5.0, 1.0, h - 11.0), 0xD0D0D0);
    // The header: ↗ then the name; the display button at the right.
    let arrow = x(4.0, 9.0, 5.0, 5.0);
    let ink = Color32::BLACK;
    p.line_segment(
        [
            arrow.left_bottom() + vec2(0.5, -0.5),
            arrow.right_top() + vec2(-0.5, 0.5),
        ],
        Stroke::new(1.0, ink),
    );
    p.add(egui::Shape::convex_polygon(
        vec![
            arrow.right_top(),
            arrow.right_top() + vec2(-4.0, 0.0),
            arrow.right_top() + vec2(0.0, 4.0),
        ],
        ink,
        Stroke::NONE,
    ));
    // The name beside the arrow, cut before the display button.
    graph_text(
        ui,
        b.left() + 9.0,
        b.top() + 15.0,
        name,
        ink,
        Some(arrow),
        w - 25.0,
    );
    let c = x(w - 13.0, 6.0, 8.0, 7.0);
    if state < 2 {
        p.rect_filled(c.expand(1.0), 0.0, Color32::WHITE);
        p.rect_filled(c, 0.0, rgb(0xD7D7D7));
        p.rect_stroke(
            c.shrink(1.0),
            0.0,
            Stroke::new(1.0, ink),
            egui::StrokeKind::Inside,
        );
    }
    p.hline(
        c.left() + 1.0..=c.right() - 1.0,
        c.center().y,
        Stroke::new(1.0, ink),
    );
    // The inner area: its left line, the header's line, the key rows.
    line(x(4.0, 19.0, w - 8.0, 1.0), 0xA1A1A1);
    line(x(4.0, 19.0, 1.0, h - 25.0), 0xA1A1A1);
    let mut top = 20.0;
    if !keys.is_empty() {
        p.rect_filled(
            x(5.0, top, w - 9.0, 14.0 * keys.len() as f32),
            0.0,
            Color32::WHITE,
        );
        for (i, (k, left)) in keys.iter().enumerate() {
            let y = top + 14.0 * i as f32;
            let cx = if *left { 8.0 } else { w - 9.0 };
            p.circle_stroke(
                b.min + vec2(cx, y + 6.5),
                1.2,
                Stroke::new(1.0, rgb(0x848484)),
            );
            graph_text(
                ui,
                b.left() + 11.0,
                b.top() + y + 11.0,
                k,
                ink,
                None,
                w - 23.0,
            );
        }
        top += 14.0 * keys.len() as f32;
    }
    let bottom = |p: &egui::Painter| {
        wpf::gradient(
            p,
            x(4.0, h - 6.0, w - 7.0, 4.0),
            rgb(0xD7D7D7),
            rgb(0xA0A0A0),
        );
        line(x(4.0, h - 2.0, w - 7.0, 1.0), 0x808080);
        line(x(4.0, h - 1.0, w - 7.0, 1.0), 0xBBBBBB);
    };
    if state != 0 {
        bottom(p);
        if selected {
            p.rect_stroke(
                b,
                4.0,
                Stroke::new(2.0, rgb(0x0078D7)),
                egui::StrokeKind::Inside,
            );
        }
        return;
    }
    wpf::gradient(p, x(5.0, top, w - 9.0, 6.0), rgb(0xD7D7D7), rgb(0xBFBFBF));
    line(x(5.0, top + 6.0, w - 9.0, 1.0), 0xA1A1A1);
    let body = x(5.0, top + 7.0, w - 9.0, h - 13.0 - top);
    p.rect_filled(body, 0.0, Color32::WHITE);
    bottom(p);
    // ponytail: no italics for the key fields (Tahoma has none
    // installed). The list scrolled by `off`; rows outside: not drawn.
    let mut clip = ui.new_child(egui::UiBuilder::new().max_rect(body));
    clip.set_clip_rect(body.intersect(ui.clip_rect()));
    for (i, (f, summary)) in fields.iter().enumerate() {
        let y = body.top() + 11.0 + 13.0 * i as f32 - off;
        if y + 4.0 < body.top() {
            continue;
        }
        if y - 9.0 > body.bottom() {
            break;
        }
        let ink = if *summary { rgb(0x808080) } else { ink };
        graph_text(&clip, b.left() + 11.0, y, f, ink, None, w - 19.0);
    }
    if selected {
        p.rect_stroke(
            b,
            4.0,
            Stroke::new(2.0, rgb(0x0078D7)),
            egui::StrokeKind::Inside,
        );
    }
}

/// The graph toolbar's icons.
#[derive(Clone, Copy)]
enum Icon {
    AddTable,
    AddLink,
    Duplicate,
    Edit,
    Delete,
    /// Left, right, top, bottom; 4: the colour table.
    Align(u8),
    Colour,
    Pointer,
    Note,
    /// In (`true`) or out.
    Zoom(bool),
    Fit,
    Pages,
    PageSetup,
}

/// BaseCraft's own drawing of a graph toolbar icon in `r`.
fn graph_icon(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, icon: Icon) {
    use egui::{Stroke, vec2};
    let rgb = crate::chrome::rgb;
    let c = r.center();
    let s = Stroke::new(1.0, ink);
    let green = if ink == wpf::INK { rgb(0x2E9E2E) } else { ink };
    let plus = |at: egui::Pos2| {
        p.rect_filled(egui::Rect::from_center_size(at, vec2(7.0, 2.0)), 0.0, green);
        p.rect_filled(egui::Rect::from_center_size(at, vec2(2.0, 7.0)), 0.0, green);
    };
    let sq = |rect: egui::Rect| p.rect_stroke(rect, 0.0, s, egui::StrokeKind::Inside);
    match icon {
        Icon::AddTable => {
            sq(egui::Rect::from_center_size(
                c + vec2(-2.0, 2.0),
                vec2(16.0, 11.0),
            ));
            plus(c + vec2(7.0, -4.0));
        }
        Icon::AddLink => {
            sq(egui::Rect::from_center_size(
                c + vec2(-1.0, 2.0),
                vec2(9.0, 7.0),
            ));
            p.hline(c.x - 11.0..=c.x - 5.0, c.y + 2.5, s);
            p.hline(c.x + 3.0..=c.x + 9.0, c.y + 2.5, s);
            plus(c + vec2(5.0, -4.0));
        }
        Icon::Duplicate => {
            plus(c + vec2(-3.0, 0.0));
            plus(c + vec2(3.0, 0.0));
        }
        Icon::Edit => {
            p.line_segment(
                [c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)],
                Stroke::new(2.0, ink),
            );
        }
        Icon::Delete => {
            sq(egui::Rect::from_center_size(
                c + vec2(0.0, 1.0),
                vec2(9.0, 12.0),
            ));
            p.hline(c.x - 6.0..=c.x + 6.0, c.y - 5.5, s);
        }
        Icon::Align(n) => {
            for i in 0..2 {
                let o = vec2(0.0, -3.0 + 6.0 * i as f32);
                let w = if n % 2 == 0 {
                    8.0 - 3.0 * i as f32
                } else {
                    5.0 + 3.0 * i as f32
                };
                sq(egui::Rect::from_center_size(c + o, vec2(w, 4.0)));
            }
        }
        Icon::Colour => {
            p.rect_filled(
                egui::Rect::from_center_size(c + vec2(-5.0, 0.0), vec2(16.0, 14.0)),
                0.0,
                rgb(0xB5B5B5),
            );
            let m = c + vec2(10.0, 0.0);
            p.add(egui::Shape::convex_polygon(
                vec![
                    m + vec2(-3.0, -1.5),
                    m + vec2(3.0, -1.5),
                    m + vec2(0.0, 1.5),
                ],
                ink,
                Stroke::NONE,
            ));
        }
        Icon::Pointer => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + vec2(-3.0, -7.0),
                    c + vec2(4.0, 2.0),
                    c + vec2(-3.0, 3.0),
                ],
                ink,
                Stroke::NONE,
            ));
        }
        Icon::Note => {
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                "A",
                egui::FontId::proportional(15.0),
                ink,
            );
        }
        Icon::Zoom(inn) => {
            p.circle_stroke(c + vec2(-1.5, -1.5), 4.5, Stroke::new(1.5, ink));
            p.line_segment(
                [c + vec2(2.0, 2.0), c + vec2(6.0, 6.0)],
                Stroke::new(2.0, rgb(0x1F3F9F)),
            );
            p.hline(c.x - 4.0..=c.x + 1.0, c.y - 1.5, s);
            if inn {
                p.vline(c.x - 1.5, c.y - 4.0..=c.y + 1.0, s);
            }
        }
        Icon::Fit => {
            sq(egui::Rect::from_center_size(c, vec2(13.0, 9.0)));
        }
        Icon::Pages => {
            let r = egui::Rect::from_center_size(c, vec2(11.0, 13.0));
            p.extend(egui::Shape::dashed_line(
                &[
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ],
                s,
                1.0,
                1.0,
            ));
        }
        Icon::PageSetup => {
            sq(egui::Rect::from_min_size(
                c + vec2(-6.0, -6.0),
                vec2(6.0, 6.0),
            ));
            sq(egui::Rect::from_min_size(
                c + vec2(0.0, 0.0),
                vec2(6.0, 6.0),
            ));
        }
    }
}

fn alert_dialog(alert: &mut Option<String>, ctx: &egui::Context) {
    let Some(text) = alert.as_ref() else { return };
    let mut ok = false;
    egui::Modal::new(egui::Id::NULL.with("md_alert")).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.label(text);
        ok = ui.button("OK").clicked();
    });
    if ok {
        *alert = None;
    }
}

/// The engine's `${Nom}` field names as typed: `Nom`.
fn unwrap_names(src: &str) -> String {
    let (mut out, mut rest) = (String::new(), src);
    while let Some(i) = rest.find("${") {
        let Some(j) = rest[i..].find('}') else { break };
        out.push_str(&rest[..i]);
        out.push_str(&rest[i + 2..i + j]);
        rest = &rest[i + j + 1..];
    }
    out + rest
}

/// The Options column (APP-05 §2.2: `Indexé`, `Non mémorisé, de fnd, = t`).
fn describe(f: &engine::Field, fields: &[&engine::Field], db: &Database) -> String {
    let d = &f.def;
    let mut parts: Vec<String> = Vec::new();
    if d.indexing() != Indexing::None {
        parts.push(l("Indexé", "Indexed").into());
    }
    match f.kind {
        FieldKind::Calculated => {
            if !d.stored() {
                parts.push(l("Non mémorisé", "Unstored").into());
            }
            // 🔸 The context only where the table has several occurrences
            // (VIS-03 shows none for Clients' one).
            let tos = || db.occurrences.iter();
            if let Some(o) = tos().find(|o| o.id == f.context)
                && tos().filter(|x| x.base_table == o.base_table).count() > 1
            {
                parts.push(lf(format!("de {}", o.name), format!("from {}", o.name)));
            }
            // The formula in the UI's language (CAL-01 §2.7, VIS-03).
            parts.push(format!(
                "= {}",
                crate::fr_names::display(&unwrap_names(f.calc.as_deref().unwrap_or_default()))
            ));
        }
        FieldKind::Summary => {
            if let Some(s) = d.summary() {
                let of = fields
                    .iter()
                    .find(|x| x.id == s.field)
                    .map_or("?", |x| x.name.as_str());
                parts.push(format!("= {} {of}", op_label(s.op)));
            }
        }
        _ => {
            // VIS-03: « Entrée auto Numéro de série ».
            let auto: Vec<&str> = [
                (d.auto_serial(), l("Numéro de série", "Serial")),
                (
                    d.auto_stamp().is_some(),
                    l("Création/Modification", "Creation/Modification"),
                ),
                (d.auto_calculation(), l("Calcul auto", "Auto-calc")),
                (d.auto_lookup(), l("Référence", "Lookup")),
            ]
            .into_iter()
            .filter_map(|(on, s)| on.then_some(s))
            .collect();
            if !auto.is_empty() {
                parts.push(format!(
                    "{} {}",
                    l("Entrée auto", "Auto-enter"),
                    auto.join(", ")
                ));
            }
        }
    }
    if d.global() {
        parts.push(l("Global", "Global").into());
    }
    parts.join(", ")
}

/// 🔸 The Advanced view's content is not specified: BaseCraft shows the
/// field's id and repetitions.
fn advanced(f: &engine::Field) -> String {
    format!(
        "id {}, {} {}",
        f.id,
        f.def.max_repetitions().max(1),
        l("répétition(s)", "repetition(s)")
    )
}

fn op_label(op: SummaryOp) -> &'static str {
    match op {
        SummaryOp::Total => l("Total de", "Total of"),
        SummaryOp::Average => l("Moyenne de", "Average of"),
        SummaryOp::Count => l("Décompte de", "Count of"),
        SummaryOp::Minimum => l("Minimum de", "Minimum of"),
        SummaryOp::Maximum => l("Maximum de", "Maximum of"),
        SummaryOp::StandardDeviation => l("Ecart type de", "Standard Deviation of"),
        SummaryOp::FractionOfTotal => l("Part dans le total de", "Fraction of Total of"),
        SummaryOp::List => l("Liste de", "List of"),
    }
}

/// « Modifier le lien »'s client area (VIS-21) and « Tri »'s (VIS-43).
const REL_SIZE: [f32; 2] = [610.0, 555.0];
const SORT_SIZE: [f32; 2] = [586.0, 439.0];

fn occurrence_menu(ui: &mut egui::Ui, id: &str, db: &Database, to: &mut u32) {
    let cur = db
        .occurrences
        .iter()
        .find(|o| o.id == *to)
        .map_or(String::new(), |o| o.name.clone());
    egui::ComboBox::from_id_salt(id)
        .selected_text(cur)
        .show_ui(ui, |ui| {
            for o in &db.occurrences {
                ui.selectable_value(to, o.id, &o.name);
            }
        });
}

fn field_menu(ui: &mut egui::Ui, id: &str, db: &Database, to: u32, f: &mut u32) {
    let fields = db
        .table_of(to)
        .map(|t| t.fields.as_slice())
        .unwrap_or_default();
    let cur = fields
        .iter()
        .find(|x| x.id == *f)
        .map_or(String::new(), |x| x.name.clone());
    egui::ComboBox::from_id_salt(id)
        .selected_text(cur)
        .show_ui(ui, |ui| {
            for x in fields {
                ui.selectable_value(f, x.id, &x.name);
            }
        });
}

/// A summary field's options as measured (VIS-41): the eight operations,
/// the table's fields (the field itself greyed), *Progressif*,
/// *Recommencer…* and *Récapituler les répétitions*.
fn summary_page(ui: &mut egui::Ui, o_: egui::Pos2, o: &mut Options, db: &Database, table: u32) {
    use wpf::at;
    let me = o.field;
    let fields: Vec<(u32, String)> = db
        .tables
        .iter()
        .find(|t| t.id == table)
        .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
        .unwrap_or_default();
    let FieldType::Summary {
        op,
        field,
        running,
        by,
    } = &mut o.spec.field_type
    else {
        return;
    };
    let intro = [
        l(
            "Utilisez une rubrique de type Statistique pour calculer un résultat pour un jeu d'enregistrements.",
            "Use a summary field to calculate a value for a set of records.",
        ),
        l(
            "Utilisez la même rubrique Statistique dans un ou plusieurs sous-récapitulatifs pour calculer un",
            "Use the same summary field in one or more subsummary parts to calculate a",
        ),
        l(
            "résultat pour chaque groupe d'enregistrements lors du tri.",
            "value for each group of records when sorted.",
        ),
    ];
    wpf::para_lines(
        ui,
        at(o_, [17.0, 37.0, 504.0, 45.0]),
        &intro.join(" "),
        &intro.join(
            "
",
        ),
    );
    wpf::text(
        ui,
        o_,
        188.0,
        86.0,
        l("Rubriques disponibles", "Available Fields"),
        wpf::INK,
    );
    let ops = [
        (SummaryOp::Total, 61.0),
        (SummaryOp::Average, 85.0),
        (SummaryOp::Count, 90.0),
        (SummaryOp::Minimum, 88.0),
        (SummaryOp::Maximum, 89.0),
        (SummaryOp::StandardDeviation, 87.0),
        (SummaryOp::FractionOfTotal, 123.0),
        (SummaryOp::List, 59.0),
    ];
    for (i, (x, w)) in ops.into_iter().enumerate() {
        let y = [102.0, 125.0, 148.0, 170.0, 193.0, 216.0, 239.0, 262.0][i];
        if wpf::radio_in(ui, at(o_, [17.0, y, w, 14.0]), op_label(x), *op == x, true) {
            *op = x;
        }
    }
    // The fields: rows 20 px from y 106, names at x 200.
    let list = |ui: &mut egui::Ui, x: f32, pick: &mut u32, salt: &str| {
        let r = at(o_, [x, 104.0, 214.0, 171.0]);
        wpf::list_box(ui, r, crate::chrome::rgb(0x828790));
        for (i, (id, n)) in fields.iter().enumerate() {
            let row = at(o_, [x + 2.0, 106.0 + 20.0 * i as f32, 210.0, 19.0]);
            let off = Some(*id) == me;
            if *pick == *id {
                let p = ui.painter();
                p.rect_filled(row, 0.0, crate::chrome::rgb(0xEFEFEF));
                let line = egui::Stroke::new(1.0, crate::chrome::rgb(0xCFCFCF));
                p.rect_stroke(row, 0.0, line, egui::StrokeKind::Inside);
            }
            let ink = if off {
                crate::chrome::rgb(0x6D6D6D)
            } else {
                wpf::ROW_INK
            };
            let t = at(o_, [x + 12.0, 108.0 + 20.0 * i as f32, 190.0, 15.0]);
            let hits = [
                wpf::row(ui, row, (salt, i)),
                wpf::cell(ui, t, 190.0, n, ink),
            ];
            if !off && hits.iter().any(|h| h.clicked()) {
                *pick = *id;
            }
        }
    };
    list(ui, 188.0, field, "md_sum_field");
    // The second list (sort field, weight): 🔸 not measured, beside the first.
    if let Some(b) = by {
        list(ui, 410.0, b, "md_sum_by");
    }
    let r = at(o_, [188.0, 287.0, 180.0, 15.0]);
    wpf::check_in(ui, r, l("Progressif", "Running total"), true, running, true);
    let mut restart = by.is_some();
    let r = at(o_, [188.0, 305.0, 307.0, 15.0]);
    let label = l(
        "Recommencer les statistiques pour chaque groupe trié",
        "Restart summary for each sorted group",
    );
    if wpf::check_in(ui, r, label, true, &mut restart, *running).clicked() {
        *by = restart.then(|| fields.iter().find(|f| Some(f.0) != me).map_or(0, |f| f.0));
    }
    wpf::text_right(
        ui,
        o_,
        181.0,
        335.0,
        l("Récapituler les répétitions :", "Summarize repetitions:"),
    );
    // ponytail: repetitions are summarised all together only (`summary.rs`).
    let all = l("Toutes ensemble", "All together");
    let r = at(o_, [188.0, 332.0, 133.0, 21.0]);
    wpf::combo(ui, r, "md_sum_reps", all, true, &[(0u8, all, true)]);
}

/// A white search box named `name` over `r`, its magnifier at `glass`.
fn search_box(ui: &mut egui::Ui, r: egui::Rect, glass: egui::Rect, s: &mut String, name: &str) {
    let p = ui.painter();
    p.rect_filled(r, 0.0, egui::Color32::WHITE);
    let ink = egui::Stroke::new(1.5, chrome::rgb(0x666666));
    p.circle_stroke(glass.min + egui::vec2(5.0, 5.0), 4.0, ink);
    p.line_segment([glass.min + egui::vec2(8.0, 8.0), glass.max], ink);
    let resp = ui.put(
        r,
        egui::TextEdit::singleline(s)
            .id_salt(("calc_search", name))
            .font(chrome::font(wpf::PX))
            .text_color(wpf::INK)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(2, 1)))
            .desired_width(r.width())
            .min_size(r.size()),
    );
    let name = name.to_owned();
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(name));
}

/// A 16 px icon named `name` (hover only): rising bars, a sort button.
fn sort_icon(ui: &egui::Ui, r: egui::Rect, name: &str) {
    region_named(ui, r, name, egui::accesskit::Role::Button);
    for (i, h) in [4.0, 8.0, 12.0].into_iter().enumerate() {
        let x = r.left() + 3.0 + 4.0 * i as f32;
        let bar = egui::Rect::from_min_max(
            egui::pos2(x, r.bottom() - 2.0 - h),
            egui::pos2(x + 2.0, r.bottom() - 2.0),
        );
        ui.painter().rect_filled(bar, 0.0, chrome::rgb(0x757575));
    }
}

/// `r` named `name` with role `role`, hover only.
fn region_named(ui: &egui::Ui, r: egui::Rect, name: &str, role: egui::accesskit::Role) {
    ui.interact(
        r,
        ui.scope_id().with(("calc_region", name)),
        egui::Sense::hover(),
    )
    .widget_info(|| egui::WidgetInfo::labeled(role, true, name));
}

/// The calculation dialog of a calculation field at VIS-13's rectangles
/// (« Calcul “NomMaj” »: context, fields, formula, operators,
/// functions, result type); `o` the capture's origin (a 33 px title bar).
fn calc_page(ui: &mut egui::Ui, o: egui::Pos2, opts: &mut Options, db: &Database, table: u32) {
    use wpf::{INK, at};
    let FieldType::Calculated {
        formula,
        stored,
        context,
        skip_empty,
    } = &mut opts.spec.field_type
    else {
        return;
    };
    let p = (&mut opts.to, &mut opts.search, &mut opts.find);
    opts.manage_links |= calc_panes(ui, o, formula, p, Some(context), db, table);
    // The result type, more options, repetitions.
    wpf::text(
        ui,
        o,
        11.0,
        405.0,
        l("Le résultat du calcul est", "Calculation result is"),
        INK,
    );
    let cur = Ty::of_data(opts.spec.data_type).label();
    let types: Vec<_> = TYPES[..6]
        .iter()
        .map(|t| (t.data(), t.label(), t.data() == opts.spec.data_type))
        .collect();
    let r = at(o, [141.0, 402.0, 120.0, 21.0]);
    if let Some(t) = wpf::combo(ui, r, "md_calc_result", cur, true, &types) {
        opts.spec.data_type = t;
    }
    let more = l("Autres options...", "Storage Options...");
    if wpf::button(ui, at(o, [282.0, 402.0, 123.0, 21.0]), more, true, false).clicked() {
        opts.define = Some(3);
    }
    let s = l("Nombre de répétitions :", "Number of repetitions:");
    wpf::text(ui, o, 11.0, 429.0, s, INK);
    let mut n = opts.spec.storage.repetitions.to_string();
    let s = l("Nombre de répétitions", "Number of repetitions");
    wpf::text_box(ui, at(o, [141.0, 428.0, 32.0, 20.0]), &mut n, s, true);
    if let Ok(x) = n.trim().parse::<u16>() {
        opts.spec.storage.repetitions = x.clamp(1, 32000);
    }
    // W5 `0020` (SCH-03 §2.4), written when the formula references a field.
    let s = l(
        "Pas de calcul si toutes les rubriques de la formule sont vides",
        "Do not evaluate if all referenced fields are empty",
    );
    wpf::check(ui, o, 196.0, 432.0, s, skip_empty, true);
    if opts.define != Some(3) {
        return;
    }
    let mut close = false;
    // 🔸 The storage dialog's layout was not captured (SCH-03 §2.7): W4
    // `0002` / `0001` / `8000` `2000` / `4000` as plain controls.
    egui::Modal::new(egui::Id::NULL.with("md_define")).show(ui.ctx(), |ui| {
        let st = &mut opts.spec.storage;
        ui.checkbox(
            &mut st.global,
            l("Utiliser le stockage global", "Use global storage"),
        );
        let mut unstored = !*stored;
        ui.checkbox(
            &mut unstored,
            l(
                "Ne pas stocker les résultats du calcul",
                "Do not store calculation results",
            ),
        );
        *stored = !unstored;
        ui.add_enabled_ui(*stored && !st.global, |ui| {
            ui.horizontal(|ui| {
                ui.label(l("Indexation :", "Indexing:"));
                for (kind, label) in [
                    (Indexing::None, l("Aucun", "None")),
                    (Indexing::Minimal, "Minimal"),
                    (Indexing::All, l("Toutes", "All")),
                ] {
                    ui.radio_value(&mut st.indexing, kind, label);
                }
            });
            ui.checkbox(
                &mut st.auto_index,
                l(
                    "Indexation automatique si nécessaire",
                    "Automatically create indexes as needed",
                ),
            );
        });
        close = ui.button("OK").clicked();
    });
    if close {
        opts.define = None;
    }
}

/// Replaces the selection text edit `id` last had while focused (egui
/// collapses it once the focus leaves) in `text` with `ins`, at the end
/// when it never had one, and puts the cursor after it. The selection is
/// kept with the text it was taken in: every formula shares the edit's id,
/// so one taken in another formula is not used.
fn insert_at_cursor(ctx: &egui::Context, id: egui::Id, text: &mut String, ins: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let n = text.chars().count();
    let sel = ctx
        .data(|d| d.get_temp::<(CCursorRange, String)>(id.with("sel")))
        .filter(|(_, t)| t == text)
        .map(|(r, _)| r);
    let (a, b) = sel.map_or((n, n), |r| {
        let (a, b) = (r.primary.index.0.min(n), r.secondary.index.0.min(n));
        (a.min(b), a.max(b))
    });
    let byte = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let (ba, bb) = (byte(a), byte(b));
    text.replace_range(ba..bb, ins);
    let end = CCursor::new(a + ins.chars().count());
    st.cursor.set_char_range(Some(CCursorRange::one(end)));
    st.store(ctx, id);
    let sel = (CCursorRange::one(end), text.clone());
    ctx.data_mut(|d| d.insert_temp(id.with("sel"), sel));
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Specify Calculation's panes at VIS-13's rectangles (context, fields,
/// formula, operators, functions; y 37 to 395 from `o`), shared by
/// calculation fields and the auto-enter and validation calculations.
/// Fields, operators and functions go in at the formula's cursor.
/// `choice`: a calculation field's context (SCH-03 §2.7), `None` where it
/// cannot be chosen. True when « Gérer les liens… » is picked.
pub(crate) fn calc_panes(
    ui: &mut egui::Ui,
    o: egui::Pos2,
    formula: &mut String,
    (to, search, find): (&mut u32, &mut String, &mut String),
    choice: Option<&mut Option<u32>>,
    db: &Database,
    table: u32,
) -> bool {
    use egui::{Color32, Sense, Stroke, vec2};
    use wpf::{INK, at};
    let line = chrome::rgb(0xC0C0C0);
    let occ = |id: u32| {
        db.occurrences
            .iter()
            .find(|x| x.id == id)
            .map_or(String::new(), |x| x.name.clone())
    };
    let first = db
        .occurrences
        .iter()
        .find(|x| x.base_table == table)
        .map_or(0, |x| x.id);
    let mut links = false;
    let mut ins: Option<String> = None;
    let s = l(
        "Evaluer ce calcul à partir du contexte :",
        "Evaluate this calculation from the context of:",
    );
    wpf::text(ui, o, 9.0, 41.0, s, INK);
    // The occurrences of the field's table, by name (SCH-03 §2.7, O40);
    // 🔸 the default is the table's first occurrence. Greyed for the
    // auto-enter and validation calculations.
    let context = choice.as_deref().copied().flatten().unwrap_or(first);
    let mut mine: Vec<(u32, String)> = db
        .occurrences
        .iter()
        .filter(|x| x.base_table == table)
        .map(|x| (x.id, x.name.clone()))
        .collect();
    mine.sort_by_key(|x| x.1.to_lowercase());
    let items: Vec<_> = mine
        .iter()
        .map(|(id, n)| (*id, n.as_str(), *id == context))
        .collect();
    let r = at(o, [254.0, 38.0, 198.0, 22.0]);
    // VIS-13: greyed too when the table has one occurrence (no choice).
    let open = choice.is_some() && mine.len() > 1;
    if let Some(id) = wpf::combo_look(ui, r, "calc_context", &occ(context), open, &items, true)
        && let Some(c) = choice
    {
        // The field list follows the context it showed.
        if *to == context {
            *to = id;
        }
        *c = (id != first).then_some(id);
    }
    // The functions pane's toggle (shown, not hidden: 🔸 always open).
    let r = at(o, [859.0, 37.0, 26.0, 26.0]);
    let s = l(
        "Afficher/masquer le volet Fonctions",
        "Show/hide the Functions pane",
    );
    region_named(ui, r, s, egui::accesskit::Role::Button);
    let blue = chrome::rgb(0x2E83D1);
    let icon = r.shrink2(vec2(5.0, 6.0));
    ui.painter()
        .rect_stroke(icon, 1.0, Stroke::new(1.5, blue), egui::StrokeKind::Inside);
    let bar = icon.with_min_x(icon.right() - 5.0);
    ui.painter().rect_filled(bar, 0.0, blue);
    for y in [65.0, 395.0] {
        chrome::line(ui, at(o, [1.0, y, 890.0, 1.0]), line);
    }
    // Fields: the table menu (the context, Tables liées, Tables non
    // liées, Gérer les liens…; `None`: a heading), a search box, the
    // fields with their type.
    let current = lf(
        format!("Table active (“{}”)", occ(context)),
        format!("Current Table (“{}”)", occ(context)),
    );
    let cur = if *to == context {
        current.clone()
    } else {
        occ(*to)
    };
    let mut others: Vec<(u32, String)> = db
        .occurrences
        .iter()
        .filter(|x| x.id != context)
        .map(|x| (x.id, x.name.clone()))
        .collect();
    others.sort_by_key(|x| x.1.to_lowercase());
    let (rel, unrel): (Vec<_>, Vec<_>) = others
        .into_iter()
        .partition(|x| db.is_related(context, x.0));
    let mut menu = vec![(Some(context), current, *to == context)];
    for (head, list) in [
        (l("Tables liées", "Related Tables"), &rel),
        (l("Tables non liées", "Unrelated Tables"), &unrel),
    ] {
        menu.push((None, head.to_string(), false));
        if list.is_empty() {
            menu.push((None, l("<Aucune>", "<None>").to_string(), false));
        }
        for (id, n) in list {
            menu.push((Some(*id), n.clone(), id == to));
        }
    }
    menu.push((
        Some(u32::MAX),
        l("Gérer les liens…", "Manage Relationships…").into(),
        false,
    ));
    let items: Vec<_> = menu
        .iter()
        .map(|(v, n, on)| (*v, n.as_str(), *on))
        .collect();
    let r = at(o, [8.0, 72.0, 203.0, 21.0]);
    match wpf::combo_look(ui, r, "calc_to", &cur, true, &items, true) {
        Some(Some(u32::MAX)) => links = true,
        Some(Some(id)) => *to = id,
        _ => {}
    }
    let s = l("Rechercher rub.", "Search fields");
    search_box(
        ui,
        at(o, [28.0, 101.0, 148.0, 19.0]),
        at(o, [13.0, 104.0, 12.0, 12.0]),
        find,
        s,
    );
    sort_icon(
        ui,
        at(o, [197.0, 102.0, 16.0, 16.0]),
        l("Trier rubriques", "Sort fields"),
    );
    let to_name = occ(*to);
    let q = find.to_lowercase();
    let fields = db
        .table_of(*to)
        .map(|t| t.fields.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|f| f.name.to_lowercase().contains(&q));
    for (i, f) in fields.enumerate() {
        let y = 128.0 + 24.0 * i as f32;
        if y > 380.0 {
            break;
        }
        let glyph = match Ty::of(f) {
            Ty::Text => "Tt",
            Ty::Number => "#",
            Ty::Calc => "fx",
            Ty::Summary => "Σ",
            _ => "◷",
        };
        let ir = at(o, [11.0, y + 2.0, 20.0, 20.0]);
        ui.painter().text(
            ir.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            chrome::font(16.0),
            chrome::rgb(0x767676),
        );
        let row = wpf::text_in(
            ui,
            at(o, [34.0, y + 5.0, 184.0, 15.0]),
            &f.name,
            &f.name,
            INK,
        );
        if row.double_clicked() {
            ins = Some(if *to == context {
                f.name.clone()
            } else {
                format!("{to_name}::{}", f.name)
            });
        }
    }
    // The splitter, then the formula in Consolas 13 px, 10 px in.
    chrome::line(ui, at(o, [219.0, 66.0, 1.0, 329.0]), line);
    let fr = at(o, [221.0, 66.0, 413.0, 329.0]);
    ui.painter().rect_filled(fr, 0.0, Color32::WHITE);
    let (mono, ..) = crate::fonts::family(Some("Consolas"), false, false);
    let edit = ui.put(
        fr,
        egui::TextEdit::multiline(formula)
            .id_salt("calc_formula")
            .font(egui::FontId::new(13.0, mono))
            .text_color(INK)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(9, 10)))
            .desired_width(fr.width())
            .min_size(fr.size()),
    );
    let s = l("Formule", "Formula");
    ui.ctx()
        .accesskit_node_builder(edit.id, |n| n.set_label(s.to_owned()));
    crate::fonts::note(ui.ctx(), edit.id, "Consolas", 13.0);
    // A syntax error's faulty part, selected once its alert is closed.
    if let Some((a, b)) =
        ui.data_mut(|d| d.remove_temp::<(usize, usize)>(egui::Id::NULL.with(CALC_SELECT)))
    {
        use egui::text::{CCursor, CCursorRange};
        let mut st = egui::TextEdit::load_state(ui.ctx(), edit.id).unwrap_or_default();
        let r = CCursorRange::two(CCursor::new(a), CCursor::new(b));
        st.cursor.set_char_range(Some(r));
        st.store(ui.ctx(), edit.id);
        ui.data_mut(|d| d.insert_temp(edit.id.with("sel"), (r, formula.clone())));
        ui.memory_mut(|m| m.request_focus(edit.id));
    } else if edit.has_focus()
        && let Some(r) =
            egui::TextEdit::load_state(ui.ctx(), edit.id).and_then(|s| s.cursor.char_range())
    {
        ui.data_mut(|d| d.insert_temp(edit.id.with("sel"), (r, formula.clone())));
    }
    // The operators: flat 32 × 16 buttons, in groups.
    for (y, op) in [
        (69.0, "\" \""),
        (85.0, "( )"),
        (101.0, "&"),
        (117.0, "¶"),
        (141.0, "="),
        (157.0, "≠"),
        (173.0, ">"),
        (189.0, "<"),
        (205.0, "≥"),
        (221.0, "≤"),
        (245.0, "+"),
        (261.0, "-"),
        (277.0, "/"),
        (293.0, "*"),
        (317.0, "not"),
        (333.0, "and"),
        (349.0, "or"),
        (365.0, "xor"),
        (381.0, "^"),
    ] {
        let r = at(o, [636.0, y, 32.0, 16.0]);
        let b = ui.interact(r, ui.scope_id().with(("calc_op", op)), Sense::click());
        b.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, op));
        if b.hovered() {
            ui.painter().rect_filled(r, 0.0, chrome::rgb(0xE5F1FB));
        }
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            op,
            chrome::font(wpf::PX),
            INK,
        );
        if b.clicked() {
            let text = match op {
                "\" \"" => "\"\"".to_string(),
                o if o.chars().all(char::is_alphabetic) => format!(" {o} "),
                o => o.to_string(),
            };
            ins = Some(text);
        }
    }
    // Functions: a search box, the call templates by name, 22 px rows.
    let s = l("Fonctions de recherche", "Search functions");
    search_box(
        ui,
        at(o, [696.0, 74.0, 155.0, 19.0]),
        at(o, [681.0, 77.0, 12.0, 12.0]),
        search,
        s,
    );
    sort_icon(
        ui,
        at(o, [871.0, 74.0, 16.0, 16.0]),
        l("Fonctions de tri", "Sort functions"),
    );
    let q = search.to_lowercase();
    // The file's custom functions, their own category first.
    let mut customs: Vec<String> = db
        .custom_functions
        .list
        .iter()
        .filter(|f| f.kind == fmp12::custom_functions::Kind::Function)
        .map(|f| match f.params.as_slice() {
            [] => f.name.clone(),
            p => format!("{} ( {} )", f.name, p.join(" ; ")),
        })
        .collect();
    customs.sort_by_key(|f| f.to_lowercase());
    customs.retain(|f| f.to_lowercase().contains(&q));
    // French: FileMaker's templates (CAL-01 §2.7), already by name.
    let mut funcs: Vec<String> = if crate::i18n::french() {
        crate::fr_names::templates()
    } else {
        let mut v: Vec<String> = calc::functions::REFERENCE
            .lines()
            .map(|f| f.trim().to_string())
            .collect();
        v.sort_by_key(|f| f.to_lowercase());
        v
    };
    funcs.retain(|f| !f.is_empty() && f.to_lowercase().contains(&q));
    let list = at(o, [671.0, 100.0, 220.0, 189.0]);
    let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list));
    egui::ScrollArea::vertical()
        .id_salt("calc_funcs")
        .auto_shrink(false)
        .show(&mut rows, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.add_space(5.0);
            let row = |ui: &mut egui::Ui, f: &str, x: f32, ink| {
                let (rr, _) = ui.allocate_exact_size(vec2(list.width(), 22.0), Sense::hover());
                let r = egui::Rect::from_min_size(rr.min + vec2(x, 0.0), vec2(198.0 - x, 16.0));
                wpf::text_in(ui, r, f, f, ink).double_clicked()
            };
            if !customs.is_empty() {
                let s = l("Fonctions personnalisées", "Custom Functions");
                row(ui, s, 5.0, chrome::rgb(0x474747));
            }
            for f in customs.iter().chain(&funcs) {
                if row(ui, f, 13.0, INK) {
                    ins = Some(f.clone());
                }
            }
        });
    chrome::line(ui, at(o, [671.0, 289.0, 220.0, 1.0]), line);
    // Description: its header, the help button (greyed), the text.
    let head = at(o, [671.0, 292.0, 220.0, 24.0]);
    ui.painter().rect_filled(head, 0.0, chrome::rgb(0xF5F5F5));
    let (bold, ..) = crate::fonts::family(Some("Segoe UI"), true, false);
    let dr = at(o, [676.0, 297.0, 53.0, 12.0]);
    let d = ui.interact(dr, ui.scope_id().with("calc_desc"), Sense::hover());
    d.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, "Description"));
    crate::fonts::note(ui.ctx(), d.id, "Segoe UI", 11.0);
    ui.painter().text(
        dr.left_center(),
        egui::Align2::LEFT_CENTER,
        "Description",
        egui::FontId::new(11.0, bold),
        chrome::rgb(0x474747),
    );
    let hr = at(o, [871.0, 295.0, 16.0, 16.0]);
    let s = l("Aide sur la fonction", "Function help");
    region_named(ui, hr, s, egui::accesskit::Role::Button);
    ui.painter()
        .circle_filled(hr.center(), 7.0, chrome::rgb(0xAEAEAE));
    ui.painter().text(
        hr.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        chrome::font(11.0),
        Color32::WHITE,
    );
    let s = l("Aucune description", "No description");
    wpf::text(ui, o, 730.0, 345.0, s, chrome::rgb(0xCECFD9));
    if let Some(t) = ins {
        insert_at_cursor(ui.ctx(), edit.id, formula, &t);
    }
    links
}

/// Where the calculation dialog finds the part of the formula to select.
const CALC_SELECT: &str = "md_calc_select";

/// Entrée automatique at VIS-04's rectangles (capture pixels from `o`);
/// Définir... opens the calculation or the lookup over it.
fn auto_enter_page(
    ui: &mut egui::Ui,
    o: egui::Pos2,
    opts: &mut Options,
    db: &Database,
    table: u32,
) {
    use AutoStamp::*;
    use wpf::{INK, at, check};
    let a = &mut opts.spec.auto_enter;
    wpf::text(
        ui,
        o,
        26.0,
        78.0,
        l(
            "Entrer automatiquement les données suivantes dans cette rubrique :",
            "Automatically enter the following data into this field:",
        ),
        INK,
    );
    // Création and Modification: one stamp at most, of the kind picked.
    let kinds = [
        (0, l("Date", "Date"), [CreationDate, ModificationDate]),
        (1, l("Heure", "Time"), [CreationTime, ModificationTime]),
        (
            2,
            l("Horodatage", "Timestamp"),
            [CreationTimestamp, ModificationTimestamp],
        ),
        (3, l("Nom", "Name"), [CreationName, ModificationName]),
        (
            4,
            l("Nom du compte", "Account Name"),
            [CreationAccountName, ModificationAccountName],
        ),
    ];
    for (side, y, label) in [
        (0, 100.0, l("Création", "Creation")),
        (1, 128.0, l("Modification", "Modification")),
    ] {
        let kind = kinds.iter().position(|k| Some(k.2[side]) == a.stamp);
        let mut on = kind.is_some();
        if check(ui, o, 26.0, y + 4.0 + side as f32, label, &mut on, true).clicked() {
            a.stamp = on.then_some(kinds[0].2[side]);
        }
        let cur = kinds[kind.unwrap_or(0)].1;
        let items: Vec<_> = kinds
            .iter()
            .map(|k| (k.0, k.1, Some(k.0) == kind))
            .collect();
        let r = at(o, [122.0, y, 175.0, 21.0]);
        if let Some(k) = wpf::combo(ui, r, &format!("md_stamp{side}"), cur, true, &items) {
            a.stamp = Some(kinds[k].2[side]);
        }
    }
    let mut on = a.serial.is_some();
    if check(
        ui,
        o,
        26.0,
        162.0,
        l("Numéro de série", "Serial number"),
        &mut on,
        true,
    )
    .clicked()
    {
        a.serial = on.then(|| "1".into());
    }
    wpf::text(ui, o, 44.0, 193.0, l("Générer :", "Generate:"), INK);
    wpf::radio(
        ui,
        o,
        104.0,
        195.0,
        l("Lors de la création", "On creation"),
        true,
        true,
    );
    // ponytail: serials are only generated on creation (no « on commit »).
    wpf::radio(
        ui,
        o,
        227.0,
        195.0,
        l("Lors de la validation", "On commit"),
        false,
        true,
    );
    wpf::text(ui, o, 44.0, 222.0, l("No de départ", "next value"), INK);
    let serial = a.serial.is_some();
    let mut none = String::new();
    let next = a.serial.as_mut().unwrap_or(&mut none);
    wpf::text_box(
        ui,
        at(o, [125.0, 218.0, 114.0, 22.0]),
        next,
        l("No de départ", "next value"),
        serial,
    );
    wpf::text(ui, o, 273.0, 222.0, l("incrément", "increment"), INK);
    let mut step = a.serial_increment.to_string();
    let r = at(o, [338.0, 218.0, 71.0, 22.0]);
    wpf::text_box(ui, r, &mut step, l("incrément", "increment"), serial);
    if let Ok(n) = step.trim().parse::<u32>() {
        a.serial_increment = n.max(1);
    }
    // ponytail: not in the field definition BaseCraft writes; inert.
    let mut last = false;
    let s = l(
        "Valeur du dernier enregistrement consulté",
        "Value from last visited record",
    );
    check(ui, o, 26.0, 250.0, s, &mut last, true);
    let mut on = a.constant.is_some();
    if check(ui, o, 26.0, 282.0, l("Données :", "Data:"), &mut on, true).clicked() {
        a.constant = on.then(String::new);
    }
    let data = a.constant.is_some();
    let mut none = String::new();
    let text = a.constant.as_mut().unwrap_or(&mut none);
    wpf::text_box(
        ui,
        at(o, [103.0, 278.0, 326.0, 58.0]),
        text,
        l("Données", "Data"),
        data,
    );
    let mut on = a.calculation.is_some();
    if check(
        ui,
        o,
        26.0,
        354.0,
        l("Résultat de calcul", "Calculated value"),
        &mut on,
        true,
    )
    .clicked()
    {
        a.calculation = on.then(String::new);
    }
    let define = l("Définir...", "Specify...");
    if wpf::button(ui, at(o, [150.0, 350.0, 79.0, 22.0]), define, true, false).clicked() {
        opts.draft = a.calculation.get_or_insert_with(String::new).clone();
        opts.define = Some(0);
    }
    let mut keep = !a.replace_existing;
    let s = l(
        "Ne pas remplacer la valeur existante de la rubrique (s'il en existe une)",
        "Do not replace existing value of field (if any)",
    );
    check(ui, o, 39.0, 380.0, s, &mut keep, a.calculation.is_some());
    a.replace_existing = !keep;
    // Looked-up value: from an occurrence related to the table's first.
    let context = db
        .occurrences
        .iter()
        .find(|o| o.base_table == table)
        .map_or(0, |o| o.id);
    let new_lookup = || {
        let from = db
            .occurrences
            .iter()
            .find(|o| o.id != context)
            .map_or(0, |o| o.id);
        Lookup {
            context,
            from,
            field: db
                .table_of(from)
                .and_then(|t| t.fields.first())
                .map_or(0, |f| f.id),
            no_match: NoMatch::DontCopy,
            copy_empty: false,
        }
    };
    let mut on = a.lookup.is_some();
    if check(
        ui,
        o,
        26.0,
        412.0,
        l("Référence externe", "Looked-up value"),
        &mut on,
        true,
    )
    .clicked()
    {
        a.lookup = on.then(new_lookup);
    }
    if wpf::button(ui, at(o, [150.0, 407.0, 79.0, 22.0]), define, true, false).clicked() {
        a.lookup.get_or_insert_with(new_lookup);
        opts.define = Some(1);
    }
    chrome::line(ui, at(o, [26.0, 445.0, 406.0, 1.0]), chrome::rgb(0xA0A0A0));
    let s = l(
        "Entrées auto. non modifiables lors de la saisie",
        "Prohibit modification of value during data entry",
    );
    check(ui, o, 26.0, 451.0, s, &mut a.prohibit_modification, true);
    let Some(page) = opts.define else { return };
    if page == 0 {
        if let Some(ok) = specify_calc(ui.ctx(), opts, db, table) {
            if ok {
                opts.spec.auto_enter.calculation = Some(std::mem::take(&mut opts.draft));
            }
            opts.define = None;
        }
        return;
    }
    let mut close = false;
    egui::Modal::new(egui::Id::NULL.with("md_define")).show(ui.ctx(), |ui| {
        ui.set_max_width(480.0);
        if let Some(lk) = opts.spec.auto_enter.lookup.as_mut() {
            ui.horizontal(|ui| {
                ui.label(l("copier depuis", "copy from"));
                occurrence_menu(ui, "md_lookup_to", db, &mut lk.from);
                field_menu(ui, "md_lookup_field", db, lk.from, &mut lk.field);
            });
            lookup_no_match(ui, lk);
        }
        close = ui.button("OK").clicked();
    });
    if close {
        opts.define = None;
    }
}

/// What a lookup copies without a match.
fn lookup_no_match(ui: &mut egui::Ui, lk: &mut Lookup) {
    let opts = [
        (NoMatch::DontCopy, l("ne rien copier", "don't copy")),
        (NoMatch::Lower, l("valeur inférieure", "next lower value")),
        (NoMatch::Higher, l("valeur supérieure", "next higher value")),
    ];
    let cur = opts.iter().find(|x| x.0 == lk.no_match).map_or("", |x| x.1);
    egui::ComboBox::from_id_salt("md_lookup_nomatch")
        .selected_text(cur)
        .show_ui(ui, |ui| {
            for (v, s) in opts {
                ui.selectable_value(&mut lk.no_match, v, s);
            }
        });
}

/// Validation at VIS-11's rectangles (capture pixels from `o`).
fn validation_page(
    ui: &mut egui::Ui,
    o: egui::Pos2,
    opts: &mut Options,
    db: &Database,
    table: u32,
) {
    use wpf::{INK, at, check, check_in};
    let grey = chrome::rgb(0x6D6D6D);
    let lists = &opts.value_lists;
    let v = &mut opts.spec.validation;
    let s = l(
        "Valider les données de cette rubrique :",
        "Validate data in this field:",
    );
    wpf::text(ui, o, 35.0, 78.0, s, INK);
    if wpf::radio(
        ui,
        o,
        33.0,
        102.0,
        l("Systématiquement", "Always"),
        v.always,
        true,
    ) {
        v.always = true;
    }
    let s = l(
        "Uniquement lors de la saisie des données",
        "Only during data entry",
    );
    if wpf::radio(ui, o, 168.0, 102.0, s, !v.always, true) {
        v.always = false;
    }
    let s = l(
        "Autoriser les modifications utilisateur",
        "Allow user to override during data entry",
    );
    check(ui, o, 33.0, 123.0, s, &mut v.allow_override, true);
    let sep = chrome::rgb(0xA0A0A0);
    chrome::line(ui, at(o, [35.0, 149.0, 386.0, 1.0]), sep);
    wpf::text(ui, o, 35.0, 156.0, l("Requérir :", "Require:"), INK);
    // ponytail: the strict data type is not in the field definition
    // BaseCraft writes; inert.
    let mut strict = false;
    let s = l("De type :", "Strict data type:");
    check_in(
        ui,
        at(o, [47.0, 170.0, 66.0, 22.0]),
        s,
        true,
        &mut strict,
        true,
    );
    let numeric = l("Numérique uniquement", "Numeric Only");
    let items = [
        (0, numeric, true),
        (1, l("Année à 4 chiffres", "4-Digit Year Date"), false),
        (2, l("Heure", "Time of Day"), false),
    ];
    wpf::combo(
        ui,
        at(o, [158.0, 170.0, 180.0, 21.0]),
        "md_strict",
        numeric,
        true,
        &items,
    );
    check(
        ui,
        o,
        47.0,
        204.0,
        l("Non vide", "Not empty"),
        &mut v.not_empty,
        true,
    );
    check(
        ui,
        o,
        147.0,
        204.0,
        l("Valeur unique", "Unique value"),
        &mut v.unique,
        true,
    );
    let s = l("Valeur existante", "Existing value");
    check(ui, o, 263.0, 204.0, s, &mut v.existing, true);
    let mut on = v.value_list.is_some();
    let s = l("Elément de la liste :", "Member of value list:");
    if check_in(
        ui,
        at(o, [47.0, 229.0, 121.0, 22.0]),
        s,
        true,
        &mut on,
        true,
    )
    .clicked()
    {
        v.value_list = if on { lists.first().map(|x| x.0) } else { None };
    }
    let cur = v
        .value_list
        .and_then(|id| lists.iter().find(|x| x.0 == id))
        .map_or(l("<inconnu>", "<unknown>"), |x| x.1.as_str());
    let items: Vec<_> = lists
        .iter()
        .map(|(id, n)| (*id, n.as_str(), v.value_list == Some(*id)))
        .collect();
    let r = at(o, [183.0, 229.0, 243.0, 21.0]);
    if let Some(id) = wpf::combo_look(ui, r, "md_vl", cur, true, &items, true) {
        v.value_list = Some(id);
    }
    let mut on = v.range.is_some();
    let s = l("Entre :", "In range:");
    if check_in(ui, at(o, [47.0, 262.0, 53.0, 22.0]), s, true, &mut on, true).clicked() {
        v.range = on.then(Default::default);
    }
    let ranged = v.range.is_some();
    let (mut lo, mut hi) = v.range.clone().unwrap_or_default();
    wpf::text_box(
        ui,
        at(o, [117.0, 262.0, 114.0, 22.0]),
        &mut lo,
        l("Entre", "In range"),
        ranged,
    );
    let et = if ranged { INK } else { grey };
    wpf::text(ui, o, 242.0, 266.0, l("et", "to"), et);
    // (Its own id: both boxes are named « Entre ».)
    ui.push_id("md_range_hi", |ui| {
        let r = at(o, [263.0, 262.0, 159.0, 22.0]);
        wpf::text_box(ui, r, &mut hi, l("Entre", "In range"), ranged);
    });
    if ranged {
        v.range = Some((lo, hi));
    }
    let mut on = v.calculation.is_some();
    let s = l("Validée par le calcul", "Validated by calculation");
    if check(ui, o, 47.0, 299.0, s, &mut on, true).clicked() {
        v.calculation = on.then(String::new);
    }
    let define = l("Définir...", "Specify...");
    if wpf::button(ui, at(o, [197.0, 295.0, 79.0, 22.0]), define, true, false).clicked() {
        opts.draft = v.calculation.get_or_insert_with(String::new).clone();
        opts.define = Some(2);
    }
    let mut on = v.max_chars.is_some();
    let s = l(
        "Nombre maximal de caractères :",
        "Maximum number of characters:",
    );
    if check(ui, o, 47.0, 333.0, s, &mut on, true).clicked() {
        v.max_chars = on.then_some(1);
    }
    let mut n = v.max_chars.unwrap_or(1).to_string();
    let s = l("Nombre maximal", "Maximum number of characters");
    wpf::text_box(
        ui,
        at(o, [245.0, 329.0, 58.0, 22.0]),
        &mut n,
        s,
        v.max_chars.is_some(),
    );
    if let (Some(m), Ok(x)) = (v.max_chars.as_mut(), n.trim().parse::<u32>()) {
        *m = x.max(1);
    }
    chrome::line(ui, at(o, [35.0, 367.0, 386.0, 1.0]), sep);
    // The message goes with a requirement.
    let any = v.not_empty
        || v.unique
        || v.existing
        || v.value_list.is_some()
        || ranged
        || v.calculation.is_some()
        || v.max_chars.is_some();
    let mut on = v.message.is_some();
    let s = l(
        "Message en cas de non-respect des critères",
        "Display custom message if validation fails",
    );
    if check(ui, o, 47.0, 375.0, s, &mut on, any).clicked() {
        v.message = on.then(String::new);
    }
    let msg = any && v.message.is_some();
    wpf::button(ui, at(o, [342.0, 373.0, 79.0, 22.0]), define, msg, false);
    let mut none = String::new();
    let text = v.message.as_mut().unwrap_or(&mut none);
    let s = l("Message", "Message");
    wpf::text_box(ui, at(o, [47.0, 404.0, 375.0, 71.0]), text, s, msg);
    if opts.define != Some(2) {
        return;
    }
    if let Some(ok) = specify_calc(ui.ctx(), opts, db, table) {
        if ok {
            opts.spec.validation.calculation = Some(std::mem::take(&mut opts.draft));
        }
        opts.define = None;
    }
}

/// Specify Calculation for an auto-enter or validation calculation (the
/// panes of a calculation field's, VIS-13) over Options for Field; edits
/// `opts.draft`. OK: `Some(true)`, Cancel or the close box: `Some(false)`.
fn specify_calc(
    ctx: &egui::Context,
    opts: &mut Options,
    db: &Database,
    table: u32,
) -> Option<bool> {
    let mut done = None;
    let title = l("Indiquer le calcul", "Specify Calculation");
    let shut = wpf::dialog(ctx, "md_specify_calc", title, [890.0, 421.0], |ui| {
        // (A 33 px title bar over this one, as calc_page.)
        let o = ui.max_rect().min - egui::vec2(1.0, 33.0);
        let p = (&mut opts.to, &mut opts.search, &mut opts.find);
        calc_panes(ui, o, &mut opts.draft, p, None, db, table);
        let b = |x: f32| {
            egui::Rect::from_min_size(
                ui.max_rect().min + egui::vec2(x, 393.0),
                egui::vec2(60.0, 22.0),
            )
        };
        if wpf::button(ui, b(750.0), "OK", true, false).clicked() {
            done = Some(true);
        }
        if wpf::button(ui, b(820.0), l("Annuler", "Cancel"), true, false).clicked() {
            done = Some(false);
        }
    });
    if shut { Some(false) } else { done }
}

/// Autres options (storage) at VIS-12's rectangles.
fn storage_page(ui: &mut egui::Ui, o: egui::Pos2, spec: &mut FieldSpec) {
    use egui::Color32;
    use wpf::{INK, at, check_in};
    let text = spec.data_type == DataType::Text;
    let s = &mut spec.storage;
    let w = Color32::WHITE;
    wpf::group(
        ui,
        o,
        [30.0, 75.0, 396.0, 110.0],
        l("Stockage global", "Global Storage"),
        w,
    );
    let t = l(
        "Une répétition utilisant le stockage global ne contient qu'une seule valeur partagée par tous les enregistrements. Une répétition de type Global peut également être utilisée comme emplacement de stockage temporaire (par exemple, dans les scripts).",
        "A field that uses global storage contains only one value that is shared across all records. A global field can also be used as a temporary storage location (for example, in scripts).",
    );
    wpf::para(ui, at(o, [45.0, 93.0, 369.0, 60.0]), t);
    let t = l(
        "Utiliser le stockage global (une seule val. pour tous les enreg.)",
        "Use global storage (one value for all records)",
    );
    check_in(
        ui,
        at(o, [45.0, 162.0, 350.0, 15.0]),
        t,
        true,
        &mut s.global,
        true,
    );
    wpf::group(
        ui,
        o,
        [30.0, 195.0, 396.0, 61.0],
        l("Répétition", "Repetition"),
        w,
    );
    let t = l(
        "Nombre maximal de répétitions :",
        "Maximum number of repetitions:",
    );
    wpf::text(ui, o, 45.0, 220.0, t, INK);
    let mut n = s.repetitions.to_string();
    wpf::text_box(ui, at(o, [232.0, 216.0, 44.0, 22.0]), &mut n, t, true);
    if let Ok(x) = n.trim().parse::<u16>() {
        s.repetitions = x.clamp(1, 32000);
    }
    wpf::group(
        ui,
        o,
        [30.0, 265.0, 396.0, 208.0],
        l("Indexation", "Indexing"),
        w,
    );
    let t = l(
        "L'indexation accélère certaines opérations telles que la recherche et prend en charge des fonctionnalités de liens relationnels et d'unicité de valeur de rubrique, au prix d'une taille de fichier plus importante et du temps nécessaire à l'indexation.",
        "Indexing improves performance for some operations like finds and supports functionality like relational joins and field value uniqueness, at the cost of increased file size and time spent indexing.",
    );
    wpf::para(ui, at(o, [45.0, 287.0, 366.0, 60.0]), t);
    wpf::text(ui, o, 45.0, 356.0, l("Indexation :", "Indexing:"), INK);
    for (x, w, kind, label, enabled) in [
        (112.0, 73.0, Indexing::None, l("Aucun", "None"), true),
        (
            196.0,
            73.0,
            Indexing::Minimal,
            l("Minimal", "Minimal"),
            text,
        ),
        (290.0, 55.0, Indexing::All, l("Toutes", "All"), true),
    ] {
        let r = at(o, [x, 357.0, w, 16.0]);
        if wpf::radio_in(ui, r, label, s.indexing == kind, enabled) {
            s.indexing = kind;
        }
    }
    let t = l(
        "Indexation automatique si nécessaire",
        "Automatically create indexes as needed",
    );
    check_in(
        ui,
        at(o, [112.0, 380.0, 252.0, 16.0]),
        t,
        true,
        &mut s.auto_index,
        true,
    );
    wpf::text(
        ui,
        o,
        45.0,
        409.0,
        l("Langue par défaut :", "Default language:"),
        INK,
    );
    // ponytail: the index language is not in the field definition
    // BaseCraft writes; French (or English) shown, inert.
    let lang = l("Français", "English");
    let r = at(o, [155.0, 405.0, 165.0, 21.0]);
    wpf::combo(ui, r, "md_language", lang, true, &[(0, lang, true)]);
    let t = l(
        "S'applique à l'indexation de texte, au tri et à la police d'affichage par défaut.",
        "Applies to text indexing, sorting and the default display font.",
    );
    wpf::para(ui, at(o, [45.0, 435.0, 358.0, 30.0]), t);
}

impl App {
    /// File › Manage › Database…: the open record is committed first
    /// (APP-05 §2.5, 🔸 when FileMaker does it) and written (autosave),
    /// then a working copy of the file's schema ([`schema_copy`]). Changes
    /// that could not be written (a new file, Layout mode's) are in the
    /// file OK edits, as Save would write it.
    pub(crate) fn open_manage_database(&mut self) {
        if !self.commit_record() {
            return;
        }
        self.flush();
        let table = self.table();
        let dirty = self.dirty;
        let Some(d) = self.doc.as_mut() else { return };
        let base = match dirty {
            true => match crate::saved_bytes(d, None).and_then(|b| d.file.replaced(b)) {
                Ok(f) => Some(f),
                Err(e) => {
                    self.error = Some(e.to_string());
                    return;
                }
            },
            false => None,
        };
        let file = match schema_copy(base.as_ref().unwrap_or(&d.file)) {
            Ok(f) => f,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let db = schema_db(&mut d.db);
        let first = db.tables.first().map_or(0, |t| t.id);
        let mut dlg = Dialog {
            file,
            changed: false,
            discard: false,
            focus_name: true,
            // APP-05 §2.6: Rubriques in a fresh file, then the last tab.
            tab: self.manage_db_tab.unwrap_or(Tab::Fields),
            alert: None,
            ask: None,
            table_sel: None,
            table_name: String::new(),
            table_order: Order::Creation,
            // A layout on another file's table has none to edit here.
            table: table
                .filter(|t| db.tables.iter().any(|x| x.id == *t))
                .unwrap_or(first),
            field_sel: None,
            order: Order::Creation,
            column: 0,
            name: String::new(),
            ty: Ty::Text,
            comment: String::new(),
            options: None,
            occ_table: first,
            occ_name: String::new(),
            rel_sel: None,
            rel_edit: None,
            graph: Graph::default(),
            specify: None,
            specify_source: 0,
            unread: unread_tables(&db),
            deleted: Vec::new(),
            db,
            base,
            log: Vec::new(),
            parked: None,
            calc_err: None,
        };
        dlg.select_table(first);
        dlg.occ_name = dlg.occurrence_name();
        self.manage_db = Some(Box::new(dlg));
    }

    /// Shows Manage Database while it is open.
    pub(crate) fn manage_database_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.manage_db.take() else {
            return;
        };
        let file = self.doc.as_ref().map_or("", |d| d.name.as_str());
        let title = lf(
            format!("Gérer la base de données pour “{file}”"),
            format!("Manage Database for “{file}”"),
        );
        dlg.type_keys(ctx);
        let mut close = None;
        // VIS-03: 714 × 484 px, the tab control 10 px in.
        let shut = wpf::dialog(ctx, "manage_database", &title, [714.0, 484.0], |ui| {
            let o = wpf::origin(ui);
            let page = wpf::at(o, [11.0, 61.0, 694.0, 407.0]);
            let tabs = [Tab::Tables, Tab::Fields, Tab::Relationships];
            let names = [
                l("Tables", "Tables"),
                l("Rubriques", "Fields"),
                l("Liens", "Relationships"),
            ];
            let sel = tabs.iter().position(|t| *t == dlg.tab).unwrap_or(1);
            wpf::tab_captions(ui, o, 13.0, 41.0, &names, sel);
            if let Some(i) = wpf::tabs(ui, o, 13.0, 41.0, &names, sel, page)
                && tabs[i] != dlg.tab
            {
                dlg.go(Then::Tab(tabs[i]));
            }
            match dlg.tab {
                Tab::Fields => dlg.fields_tab(ui, o),
                Tab::Tables => dlg.tables_tab(ui, o),
                Tab::Relationships => dlg.relationships_tab(ui, o),
            }
            let b = |x: f32| wpf::at(o, [x, 483.0, 75.0, 22.0]);
            wpf::button(ui, b(11.0), l("Imprimer...", "Print..."), false, false);
            if wpf::button(ui, b(550.0), "OK", true, false).clicked() {
                close = Some(true);
            }
            if wpf::button(ui, b(630.0), l("Annuler", "Cancel"), true, false).clicked() {
                close = Some(false);
            }
            dlg.relationship_dialog(ui.ctx());
            dlg.specify_dialog(ui.ctx(), file);
            dlg.ask_dialog(ui.ctx());
            if dlg.options.is_none() {
                alert_dialog(&mut dlg.alert, ui.ctx());
            }
        });
        if shut {
            close = Some(false);
        }
        dlg.options_dialog(ctx);
        if close.is_some() {
            self.manage_db_tab = Some(dlg.tab);
        }
        match close {
            Some(true) => {
                if let Err(e) = self.commit_manage_database(&dlg) {
                    dlg.alert = Some(e);
                    self.manage_db = Some(dlg);
                }
            }
            Some(false) if dlg.changed => {
                dlg.ask = Some(Ask::CancelAll);
                self.manage_db = Some(dlg);
            }
            Some(false) => {}
            None if dlg.discard => {}
            None => self.manage_db = Some(dlg),
        }
    }

    /// Import Records into a new table: a table named after `base` (`base
    /// 2`… when taken) with `fields`, its occurrence and layout, as
    /// Manage Database's Create and OK make it. `import` fills the working
    /// copy's table, so that a failure leaves the open file as it was.
    /// 🔸 The standard fields are not added. `None`: the open record could
    /// not be committed (its own alert says why).
    pub(crate) fn import_new_table(
        &mut self,
        base: &str,
        fields: Vec<FieldSpec>,
        import: impl FnOnce(&mut Database, u32) -> Result<engine::import::Report, String>,
    ) -> Result<Option<(u32, engine::import::Report)>, String> {
        if !self.doc.as_ref().is_some_and(|d| d.db.full_access()) {
            return Err(crate::security_ui::denied().to_string());
        }
        self.open_manage_database();
        let Some(mut dlg) = self.manage_db.take() else {
            return Ok(None);
        };
        // Room for « 2 », « 3 »… within 100 characters; the names compared
        // as the file's catalog does (« Élèves » and « eleves » clash).
        use fmstore::tables::check_name;
        let base = check_name(&crate::launch::fit_name(base, 95), [])
            .map_or_else(|_| "Table".to_string(), |b| b.name);
        let name = std::iter::once(base.clone())
            .chain((2..=9999).map(|n| format!("{base} {n}")))
            .find_map(|n| check_name(&n, dlg.db.tables.iter().map(|t| t.name.as_str())).ok())
            .map_or(base, |n| n.name);
        let made = dlg.edit(move |ed| {
            let (t, _, _) = ed.add_table(&name)?;
            for f in &fields {
                ed.add_field(t, f)?;
            }
            Ok(t)
        });
        let t = made.ok_or_else(|| dlg.alert.take().unwrap_or_default())?;
        let report = import(&mut dlg.db, t)?;
        self.commit_manage_database(&dlg)?;
        let filled = dlg.db.tables.iter_mut().find(|x| x.id == t);
        let d = self.doc.as_mut().ok_or("no file")?;
        if let (Some(from), Some(to)) = (filled, d.db.tables.iter_mut().find(|x| x.id == t)) {
            std::mem::swap(from, to);
        }
        Ok(Some((t, report)))
    }

    /// OK: the working copy's schema replaces the file's; records stay.
    /// Nothing is written without a change, nor when the working copy
    /// lost something the user did not delete ([`lost`]).
    pub(crate) fn commit_manage_database(&mut self, dlg: &Dialog) -> Result<(), String> {
        if !dlg.changed {
            return Ok(());
        }
        let d = self.doc.as_mut().ok_or("no file")?;
        if let Some(what) = lost(&d.db, &dlg.db, &dlg.deleted) {
            return Err(lf(
                format!(
                    "Les modifications ne sont pas enregistrées : elles perdraient {what}, que vous n'avez pas supprimé."
                ),
                format!(
                    "The changes are not saved: they would lose {what}, which you did not delete."
                ),
            ));
        }
        // The same edits on the whole file (records and indexes included).
        let base = dlg.base.as_ref().unwrap_or(&d.file);
        let edited = Editor::open(base).map_err(EditError::from).and_then(|ed| {
            let ed = dlg.log.iter().try_fold(ed, |ed, e| e(ed))?;
            Ok(ed.finish()?)
        });
        let bytes = edited.map_err(|e| message(&e, false))?;
        let new = base.replaced(bytes).map_err(|e| e.to_string())?;
        if shape(&new).map_err(|e| e.to_string())? != shape(&dlg.file).map_err(|e| e.to_string())? {
            return Err(l(
                "Les modifications ne sont pas enregistrées : le fichier ne donne pas le même résultat que la copie de travail.",
                "The changes are not saved: the file does not give the same result as the working copy.",
            )
            .into());
        }
        d.db.reload_schema(&mut d.file, new.bytes().to_vec())
            .map_err(|e| e.to_string())?;
        crate::design::reload_layouts(d);
        self.layout = self.layout.min(d.layouts.len().saturating_sub(1));
        self.dirty = true;
        Ok(())
    }
}

/// APP-05's vectors G01–G22 that the app can run (G08 and G09's paste
/// need Copier / Coller, not built yet), on a blank file (one table, no
/// fields) in the French UI.
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn harness() -> Harness<'static, App> {
        harness_dt(0.25)
    }

    /// A double click needs two clicks within 0.3 s, steps included.
    fn harness_dt(dt: f32) -> Harness<'static, App> {
        let mut app = App::default();
        // An empty table (Create › Blank adds the standard fields).
        let name = crate::launch::t("Untitled");
        app.open_more(name.into(), fmp12::schema_edit::new_file(name).unwrap());
        let mut h = Harness::builder()
            .with_size([1200.0, 1000.0])
            .with_step_dt(dt)
            .with_context_setup(|ctx| {
                ctx.add_font_provider(std::sync::Arc::new(
                    egui_system_font_provider::SystemFontProvider::new(),
                ));
            })
            .build_eframe(move |cc| {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
                app
            });
        h.run_steps(2);
        h.state_mut().open_manage_database();
        h.run_steps(12);
        h
    }

    /// A label's text is shown.
    fn shown(h: &Harness<'_, App>, text: &str) -> bool {
        h.query_all_by_value(text).next().is_some()
    }

    fn dlg<'a>(h: &'a mut Harness<'_, App>) -> &'a mut Dialog {
        h.state_mut().manage_db.as_mut().unwrap()
    }

    /// Clicks `label` in the dialog on top (drawn last).
    fn click(h: &mut Harness<'_, App>, label: &str) {
        h.get_all_by_label(label).last().unwrap().click();
        h.run_steps(12);
    }

    /// Types into Nom (the state egui's text edit writes) and picks Type.
    fn boxes(h: &mut Harness<'_, App>, name: &str, ty: Ty) {
        let d = dlg(h);
        d.name = name.into();
        d.ty = ty;
        h.run_steps(1);
    }

    fn create(h: &mut Harness<'_, App>, name: &str, ty: Ty) {
        boxes(h, name, ty);
        click(h, l("Créer", "Create"));
    }

    fn alert(h: &mut Harness<'_, App>) -> Option<String> {
        dlg(h).alert.clone()
    }

    fn names(h: &mut Harness<'_, App>) -> Vec<String> {
        dlg(h).listed().iter().map(|f| f.name.clone()).collect()
    }

    fn selected(h: &mut Harness<'_, App>) -> Option<String> {
        let d = dlg(h);
        d.field_sel.and_then(|f| d.field(f)).map(|f| f.name.clone())
    }

    /// G01–G07, G10–G13: the Rubriques tab.
    #[test]
    fn fields_tab() {
        let mut h = harness();
        // G01: Rubriques, Nom empty, Texte, only Créer.
        assert_eq!(dlg(&mut h).tab, Tab::Fields);
        assert!(dlg(&mut h).name.is_empty());
        assert_eq!(dlg(&mut h).ty, Ty::Text);
        assert_eq!(
            dlg(&mut h).field_buttons(),
            [true, false, false, false, false]
        );
        assert!(shown(&h, l("0 rubrique", "0 field")));
        // G02: empty name.
        create(&mut h, "", Ty::Text);
        assert_eq!(alert(&mut h).as_deref(), Some(empty_name_message()));
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none());
        create(&mut h, "t", Ty::Text);
        // G03: appended, selected, the count; the boxes keep their values.
        create(&mut h, "nf1", Ty::Text);
        assert_eq!(names(&mut h), ["t", "nf1"]);
        assert_eq!(selected(&mut h).as_deref(), Some("nf1"));
        assert_eq!(dlg(&mut h).name, "nf1");
        assert!(shown(&h, l("2 rubriques", "2 fields")));
        assert_eq!(dlg(&mut h).field_buttons(), [true, false, true, true, true]);
        // G04: Dupliquer.
        click(&mut h, l("Dupliquer", "Duplicate"));
        assert_eq!(
            names(&mut h),
            ["t", "nf1", &format!("nf1 {}", l("Copie", "Copy"))]
        );
        assert_eq!(
            selected(&mut h).as_deref(),
            Some(format!("nf1 {}", l("Copie", "Copy")).as_str())
        );
        // G05: select nf1, Nom nf2, Modifier (Options… off meanwhile).
        click(&mut h, "nf1");
        boxes(&mut h, "nf2", Ty::Text);
        assert_eq!(dlg(&mut h).field_buttons(), [true, true, true, true, false]);
        click(&mut h, l("Modifier", "Change"));
        assert_eq!(
            names(&mut h),
            ["t", "nf2", &format!("nf1 {}", l("Copie", "Copy"))]
        );
        // G06: a used name, any case.
        create(&mut h, "T", Ty::Text);
        assert_eq!(
            alert(&mut h).as_deref(),
            Some(message(&EditError::Exists("T".into()), false).as_str())
        );
        click(&mut h, "OK");
        // G07: AND → the formula warning; Annuler creates nothing.
        create(&mut h, "AND", Ty::Text);
        assert_eq!(dlg(&mut h).ask, Some(Ask::OddName(Target::CreateField)));
        click(&mut h, l("Annuler", "Cancel"));
        assert_eq!(names(&mut h).len(), 3);
        // … and OK creates it.
        create(&mut h, "a::b", Ty::Text);
        click(&mut h, "OK");
        assert_eq!(names(&mut h).last().map(String::as_str), Some("a::b"));
        // G10: nf2 Texte → Nombre with Ctrl+N: no message.
        click(&mut h, "nf2");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        h.run_steps(1);
        assert_eq!(dlg(&mut h).ty, Ty::Number);
        click(&mut h, l("Modifier", "Change"));
        assert!(dlg(&mut h).ask.is_none() && alert(&mut h).is_none());
        let nf2 = dlg(&mut h).field_by("nf2");
        assert_eq!(dlg(&mut h).field(nf2).unwrap().data_type, DataType::Number);
        // G11: t Texte → Date with Ctrl+D: the message; Annuler keeps Texte.
        click(&mut h, "t");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
        h.run_steps(1);
        click(&mut h, l("Modifier", "Change"));
        assert_eq!(dlg(&mut h).ask, Some(Ask::DateSwitch));
        assert!(shown(&h, date_message()));
        click(&mut h, l("Annuler", "Cancel"));
        let t = dlg(&mut h).field_sel.unwrap();
        assert_eq!(dlg(&mut h).field(t).unwrap().data_type, DataType::Text);
        dlg(&mut h).ty = Ty::Text;
        // G12: the third column's header cycles.
        let header = l(
            "Options / Commentaires / Avancé   (cliquer pour permuter)",
            "Options / Comments / Advanced   (click to toggle)",
        );
        for want in [1, 2, 0] {
            click(&mut h, header);
            assert_eq!(dlg(&mut h).column, want);
        }
        // G13: Supprimer nf1 Copie → confirmation, then nf2 (before it).
        click(&mut h, &format!("nf1 {}", l("Copie", "Copy")));
        click(&mut h, l("Supprimer", "Delete"));
        let copy = dlg(&mut h).field_by(&format!("nf1 {}", l("Copie", "Copy")));
        assert_eq!(dlg(&mut h).ask, Some(Ask::DeleteField(copy)));
        click(&mut h, l("Supprimer", "Delete"));
        assert_eq!(names(&mut h), ["t", "nf2", "a::b"]);
        assert_eq!(selected(&mut h).as_deref(), Some("nf2"));
    }

    /// G09's question: an unsaved Nom, then another field picked.
    #[test]
    fn save_first() {
        let mut h = harness();
        create(&mut h, "a", Ty::Text);
        create(&mut h, "b", Ty::Text);
        click(&mut h, "a");
        boxes(&mut h, "a2", Ty::Text);
        let b = dlg(&mut h).field_by("b");
        click(&mut h, "b");
        assert_eq!(dlg(&mut h).ask, Some(Ask::SaveFirst(Then::Field(b))));
        assert!(shown(
            &h,
            &lf(
                "Enregistrer d'abord les modifications apportées à “a” ?".into(),
                "Save changes to “a” first?".into()
            )
        ));
        click(&mut h, l("Enregistrer", "Save"));
        assert_eq!(names(&mut h), ["a2", "b"]);
        assert_eq!(selected(&mut h).as_deref(), Some("b"));
        // Ne pas enregistrer drops the change.
        boxes(&mut h, "b2", Ty::Text);
        click(&mut h, "a2");
        click(&mut h, l("Ne pas enregistrer", "Don't Save"));
        assert_eq!(names(&mut h), ["a2", "b"]);
        assert_eq!(selected(&mut h).as_deref(), Some("a2"));
    }

    /// G15–G21: tables, occurrences, a relationship, OK.
    #[test]
    fn tables_relationships_ok() {
        let mut h = harness();
        create(&mut h, "Clé primaire", Ty::Text);
        let k1 = dlg(&mut h).field_sel.unwrap();
        click(&mut h, "Tables");
        let first = dlg(&mut h).db.tables[0].name.clone();
        // The first table is selected; Créer with its name: G17.
        assert_eq!(dlg(&mut h).table_name, first);
        click(&mut h, l("Créer", "Create"));
        assert_eq!(
            alert(&mut h).as_deref(),
            Some(message(&EditError::Exists(String::new()), true).as_str())
        );
        click(&mut h, "OK");
        dlg(&mut h).table_name.clear();
        h.run_steps(1);
        click(&mut h, l("Créer", "Create"));
        assert_eq!(alert(&mut h).as_deref(), Some(empty_name_message()));
        click(&mut h, "OK");
        // G15: T2 with its five fields and occurrence.
        dlg(&mut h).table_name = "T2".into();
        h.run_steps(1);
        click(&mut h, l("Créer", "Create"));
        assert!(shown(
            &h,
            l("5 rubriques, 0 enregistrements", "5 fields, 0 records")
        ));
        assert!(shown(
            &h,
            l(
                "2 tables définies dans ce fichier",
                "2 tables defined in this file"
            )
        ));
        let t2 = dlg(&mut h).table_sel.unwrap();
        let fields: Vec<String> = dlg(&mut h)
            .db
            .tables
            .iter()
            .find(|t| t.id == t2)
            .unwrap()
            .fields
            .iter()
            .map(|f| f.name.clone())
            .collect();
        assert_eq!(
            fields,
            standard_fields()
                .iter()
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
        );
        // G16: T2 → T3 renames its occurrence too.
        dlg(&mut h).table_name = "T3".into();
        h.run_steps(1);
        click(&mut h, l("Modifier", "Change"));
        let tos: Vec<String> = dlg(&mut h)
            .db
            .occurrences
            .iter()
            .map(|o| o.name.clone())
            .collect();
        assert!(
            tos.contains(&"T3".to_string()) && !tos.contains(&"T2".to_string()),
            "{tos:?}"
        );
        // G18: Supprimer opens « Supprimer des tables »; cancelled.
        click(&mut h, l("Supprimer", "Delete"));
        assert!(shown(&h, l("Supprimer des tables", "Delete Tables")));
        assert!(
            h.query_by_label(l(
                "Supprimer également les occurrences de ces tables dans le graphique",
                "Also delete occurrences of these tables in the graph"
            ))
            .is_some()
        );
        click(&mut h, l("Annuler", "Cancel"));
        assert_eq!(dlg(&mut h).db.tables.len(), 2);
        // G19: an occurrence of the first table: « <table> 2 ».
        click(&mut h, l("Liens", "Relationships"));
        assert_eq!(dlg(&mut h).occ_name, format!("{first} 2"));
        // « Ajouter une table » lists the tables; the first is picked.
        click(&mut h, l("Ajouter une table", "Add Table"));
        h.get_all_by_label(&first)
            .rfind(|n| n.accesskit_node().role() == egui::accesskit::Role::Button)
            .unwrap()
            .click();
        h.run_steps(12);
        let occ2 = dlg(&mut h)
            .db
            .occurrences
            .iter()
            .find(|o| o.name == format!("{first} 2"))
            .unwrap()
            .id;
        // G20: « <table> 2::Clé primaire = T3::Clé primaire » (the menus'
        // picks set directly).
        let (t3_to, key) = {
            let d = dlg(&mut h);
            let o = d.db.occurrences.iter().find(|o| o.name == "T3").unwrap().id;
            (o, d.db.table_of(o).unwrap().fields[0].id)
        };
        click(&mut h, l("Ajouter un lien", "Add Relationship"));
        assert!(rel_shown(&h));
        assert!(disabled(&h, "OK"), "OK greyed until a pair is added");
        {
            let e = dlg(&mut h).rel_edit.as_mut().unwrap();
            assert_eq!(e.op, JoinOp::Equal);
            (e.spec.left, e.spec.right, e.lf, e.rf) = (occ2, t3_to, k1, key);
        }
        h.run_steps(1);
        click(&mut h, l("Ajouter", "Add"));
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        assert!(dlg(&mut h).rel_edit.is_none());
        assert!(
            h.query_by_label(&format!(
                "{first} 2::Clé primaire = T3::{}",
                l("Clé primaire", "PrimaryKey")
            ))
            .is_some()
        );
        // G21: OK, no question; tables, occurrences and layout at once.
        click(&mut h, "OK");
        assert!(h.state().manage_db.is_none());
        let d = h.state().doc.as_ref().unwrap();
        let tables: Vec<&str> = d.db.tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(tables, [first.as_str(), "T3"]);
        assert!(
            d.db.occurrences
                .iter()
                .any(|o| o.name == format!("{first} 2"))
        );
        assert_eq!(d.db.relationships.len(), 1);
        let layouts: Vec<&str> = d.layouts.iter().map(|l| l.name.as_str()).collect();
        assert!(layouts.contains(&"T3"), "{layouts:?}");
        assert!(h.state().dirty);
    }

    /// The control labelled `label` on top is greyed.
    fn disabled(h: &Harness<'_, App>, label: &str) -> bool {
        h.get_all_by_label(label)
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    }

    /// « Modifier le lien » is up: its two « Trier » boxes are shown.
    fn rel_shown(h: &Harness<'_, App>) -> bool {
        h.query_all_by_label(l("Trier les enregistrements", "Sort records"))
            .count()
            == 2
    }

    /// The client area `wpf::dialog` drew for `key` (embedded).
    fn client(h: &Harness<'_, App>, key: &str) -> egui::Rect {
        h.ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::NULL.with(key).with("client")))
            .unwrap()
    }

    /// Every control labelled `label` lies in `r`.
    fn all_in(h: &Harness<'_, App>, label: &str, r: egui::Rect) -> Vec<egui::Rect> {
        let v: Vec<egui::Rect> = h.get_all_by_label(label).map(|n| n.rect()).collect();
        for x in &v {
            assert!(r.contains_rect(*x), "{label}: {x:?} outside {r:?}");
        }
        v
    }

    fn drag(h: &mut Harness<'_, App>, a: egui::Pos2, b: egui::Pos2) {
        drag_by(h, egui::PointerButton::Primary, a, b);
    }

    fn drag_by(h: &mut Harness<'_, App>, with: egui::PointerButton, a: egui::Pos2, b: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: with,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.event(egui::Event::PointerMoved(a));
        h.run_steps(1);
        h.event(button(a, true));
        h.run_steps(1);
        for i in 1..=4 {
            h.event(egui::Event::PointerMoved(a + (b - a) * (i as f32 / 4.0)));
            h.run_steps(1);
        }
        h.event(button(b, false));
        h.run_steps(2);
    }

    /// A drag from a field of one occurrence onto a field of another adds
    /// `a::f = b::g`; a drag from the header still moves the box.
    #[test]
    fn graph_drag_field_to_field_links() {
        let mut h = harness();
        let first = dlg(&mut h).db.tables[0].id;
        let field = |name: &str| FieldSpec::new(name, DataType::Text);
        let (k, t2_to, by) = dlg(&mut h)
            .edit(move |ed| {
                let k = ed.add_field(first, &field("Clé"))?;
                let (t2, t2_to, _) = ed.add_table("T2")?;
                let by = ed.add_field(t2, &field("Réf"))?;
                Ok((k, t2_to, by))
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        let n0 = dlg(&mut h).db.relationships.len();
        let first_to = dlg(&mut h).db.occurrences[0].id;
        let rect = |h: &Harness<'_, App>, to: u32| {
            let name = h
                .state()
                .manage_db
                .as_ref()
                .unwrap()
                .db
                .occurrences
                .iter()
                .find(|o| o.id == to)
                .unwrap()
                .name
                .clone();
            h.get_by_label(&format!("occurrence {name}")).rect()
        };
        let row = |h: &Harness<'_, App>, to: u32, f: u32| {
            let d = h.state().manage_db.as_ref().unwrap();
            let t = d.db.table_of(to).unwrap();
            let i = t.fields.iter().position(|x| x.id == f).unwrap() as f32;
            // No key rows yet: the fields start 28 px down.
            let b = rect(h, to);
            egui::pos2(b.left() + 30.0, b.top() + 28.0 + 13.0 * i + 6.0)
        };
        let (a, b) = (row(&h, first_to, k), row(&h, t2_to, by));
        drag(&mut h, a, b);
        let d = dlg(&mut h);
        assert_eq!(d.db.relationships.len(), n0 + 1, "no relationship added");
        let r = d.db.relationships.last().unwrap();
        assert_eq!((r.left, r.right), (first_to, t2_to));
        assert_eq!(
            (r.predicates[0].left_field, r.predicates[0].right_field),
            (k, by)
        );
        // The header moves the box and adds nothing.
        let top = rect(&h, t2_to);
        let head = top.left_top() + egui::vec2(40.0, 10.0);
        drag(&mut h, head, head + egui::vec2(30.0, 20.0));
        assert_eq!(dlg(&mut h).db.relationships.len(), n0 + 1);
        let moved = rect(&h, t2_to).min - top.min;
        assert!(
            (moved - egui::vec2(30.0, 20.0)).length() < 4.0,
            "moved {moved:?}"
        );
    }

    /// The rectangle of occurrence `name`'s box, if drawn.
    fn occ_rect(h: &Harness<'_, App>, name: &str) -> Option<egui::Rect> {
        h.query_by_label(&format!("occurrence {name}"))
            .map(|n| n.rect())
    }

    /// A field row's centre in a box with no key rows, its list scrolled
    /// by `off`.
    fn field_row(b: egui::Rect, i: usize, off: f32) -> egui::Pos2 {
        egui::pos2(
            b.left() + 30.0,
            b.top() + 28.0 + 13.0 * i as f32 + 6.0 - off,
        )
    }

    /// Boxes below the view come into it with the scroll bar's arrow,
    /// and a drag between fields relates them there; a middle-button
    /// drag on the background pans.
    #[test]
    fn graph_scrolls_to_far_boxes() {
        let mut h = harness();
        let tos = dlg(&mut h)
            .edit(|ed| {
                let mut v = Vec::new();
                for i in 2..=8 {
                    let (t, to, _) = ed.add_table(&format!("T{i}"))?;
                    let f = ed.add_field(t, &FieldSpec::new("Réf", DataType::Text))?;
                    v.push((to, f));
                }
                Ok(v)
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        // The boxes stand where the file puts them: a row, T7 far right.
        assert!(occ_rect(&h, "T7").is_none(), "T7 out of sight at first");
        let t7 = occ(&mut h, "T7").left;
        let clicks = ((t7 + 131.0 + 22.0 - 631.0) / 20.0).ceil();
        for _ in 0..clicks as usize {
            click(&mut h, l("défiler vers la droite", "scroll right"));
        }
        assert_eq!(dlg(&mut h).graph.scroll.x, 20.0 * clicks);
        let (t7, t6) = (occ_rect(&h, "T7").unwrap(), occ_rect(&h, "T6").unwrap());
        let n0 = dlg(&mut h).db.relationships.len();
        drag(&mut h, field_row(t7, 0, 0.0), field_row(t6, 0, 0.0));
        let d = dlg(&mut h);
        assert_eq!(d.db.relationships.len(), n0 + 1, "no relationship added");
        let r = d.db.relationships.last().unwrap();
        assert_eq!((r.left, r.right), (tos[5].0, tos[4].0));
        assert_eq!(r.predicates[0].left_field, tos[5].1);
        // Vertical arrows: nothing below the row to scroll to.
        click(&mut h, l("défiler vers le bas", "scroll down"));
        assert_eq!(dlg(&mut h).graph.scroll.y, 0.0);
        // The middle button pans (from the empty right of the graph).
        let g = h.get_by_label(l("graphe", "graph")).rect();
        let a = egui::pos2(g.left() + 600.0, g.top() + 200.0);
        let x0 = dlg(&mut h).graph.scroll.x;
        drag_by(
            &mut h,
            egui::PointerButton::Middle,
            a,
            a - egui::vec2(40.0, 0.0),
        );
        let x = dlg(&mut h).graph.scroll.x;
        assert!((x - x0 - 40.0).abs() < 4.0, "scroll {x}");
    }

    /// The wheel over a box scrolls its field list, so a field below the
    /// box's bottom can be dragged onto another.
    #[test]
    fn graph_box_fields_scroll() {
        let mut h = harness();
        let first = dlg(&mut h).db.tables[0].id;
        let (k, t2_to, last) = dlg(&mut h)
            .edit(move |ed| {
                let k = ed.add_field(first, &FieldSpec::new("Clé", DataType::Text))?;
                let (t2, t2_to, _) = ed.add_table("T2")?;
                let mut last = 0;
                for i in 1..=12 {
                    last =
                        ed.add_field(t2, &FieldSpec::new(&format!("F{i:02}"), DataType::Text))?;
                }
                Ok((k, t2_to, last))
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        let first_to = dlg(&mut h).db.occurrences[0].id;
        let first_name = dlg(&mut h).db.occurrences[0].name.clone();
        let b = occ_rect(&h, "T2").unwrap();
        let n = dlg(&mut h).db.table_of(t2_to).unwrap().fields.len();
        h.event(egui::Event::PointerMoved(b.center()));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -400.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(12);
        let off = dlg(&mut h).graph.fields_off[&t2_to];
        assert_eq!(off, fields_overflow(b.height(), 0, n));
        assert_eq!(dlg(&mut h).graph.scroll, egui::Vec2::ZERO, "graph kept");
        let a = occ_rect(&h, &first_name).unwrap();
        let ki = dlg(&mut h).db.table_of(first_to).unwrap().fields.len() - 1;
        drag(&mut h, field_row(b, n - 1, off), field_row(a, ki, 0.0));
        let r = dlg(&mut h).db.relationships.last().cloned().unwrap();
        assert_eq!((r.left, r.right), (t2_to, first_to));
        assert_eq!(
            (r.predicates[0].left_field, r.predicates[0].right_field),
            (last, k)
        );
    }

    /// A double-click on an occurrence opens « Sélectionner la table »; OK
    /// renames it.
    #[test]
    fn graph_double_click_renames_occurrence() {
        let mut h = harness_dt(0.02);
        click(&mut h, l("Liens", "Relationships"));
        h.run_steps(20);
        let (to, name) = {
            let o = &dlg(&mut h).db.occurrences[0];
            (o.id, o.name.clone())
        };
        let label = format!("occurrence {name}");
        h.get_by_label(&label).click();
        h.get_by_label(&label).click();
        h.run_steps(4);
        assert!(
            h.query_by_label(l("Sélectionner la table", "Specify Table"))
                .is_some()
        );
        dlg(&mut h).specify.as_mut().unwrap().1 = "Clients".into();
        h.run_steps(1);
        click(&mut h, "OK");
        let d = dlg(&mut h);
        assert!(d.specify.is_none());
        assert_eq!(
            d.db.occurrences.iter().find(|o| o.id == to).unwrap().name,
            "Clients"
        );
    }

    /// SCH-04 v1.5 §2.8 (V20–V22): « Sélectionner la table » lists the
    /// tables with the base table selected and Nom = the name; picking
    /// `T2` (an occurrence `T2` exists) gives « T2 2 »; OK moves the
    /// occurrence to `T2`, renamed, at the front, its relationship kept:
    /// its match field (missing in `T2`) is no key row any more. v1.6
    /// (V23): « Modifier le lien » then lists it as « <inconnu> ».
    #[test]
    fn graph_select_table_changes_base_table() {
        let mut h = harness_dt(0.02);
        let first = dlg(&mut h).db.tables[0].id;
        let fo = dlg(&mut h).db.occurrences[0].id;
        let (c, t2) = dlg(&mut h)
            .edit(move |ed| {
                // V23: `k` after another field, so T2's first field differs.
                ed.add_field(first, &FieldSpec::new("k0", DataType::Text))?;
                let k = ed.add_field(first, &FieldSpec::new("k", DataType::Text))?;
                let c = ed.add_occurrence(first, "C")?;
                ed.add_relationship(&RelationshipSpec::equal(fo, k, c, k))?;
                let (t2, ..) = ed.add_table("T2")?;
                // V23: a field of T2's, not the match field's id.
                let f = ed.add_field(t2, &FieldSpec::new("t2f", DataType::Text))?;
                assert_ne!(f, k);
                Ok((c, t2))
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        h.run_steps(20);
        // C showing its key fields only: one key row.
        click(&mut h, &format!("{} C", l("afficher", "display")));
        assert_eq!(occ_rect(&h, "C").unwrap().height(), 40.0);
        let rels = dlg(&mut h).db.relationships.clone();
        h.run_steps(20);
        h.get_by_label("occurrence C").click();
        h.get_by_label("occurrence C").click();
        h.run_steps(4);
        // V20.
        assert!(
            h.query_by_label(l("Sélectionner la table", "Specify Table"))
                .is_some(),
            "{:?}",
            dlg(&mut h).specify
        );
        let base = dlg(&mut h).db.tables[0].name.clone();
        assert_eq!(dlg(&mut h).specify, Some((c, "C".into(), first)));
        let listed = |h: &Harness<'_, App>, n: &str| {
            h.query_all_by_label(n)
                .any(|x| x.accesskit_node().role() == egui::accesskit::Role::Button)
        };
        assert!(listed(&h, &base) && listed(&h, "T2"));
        crate::ui_tests::shot(&mut h, "md_select_table");
        // V21.
        h.get_all_by_label("T2")
            .rfind(|x| x.accesskit_node().role() == egui::accesskit::Role::Button)
            .unwrap()
            .click();
        h.run_steps(3);
        assert_eq!(dlg(&mut h).specify, Some((c, "T2 2".into(), t2)));
        // V22.
        click(&mut h, "OK");
        let o = occ(&mut h, "T2 2");
        assert_eq!((o.id, o.base_table, o.order, o.state), (c, t2, 1, 1));
        assert!(dlg(&mut h).specify.is_none());
        assert_eq!(dlg(&mut h).db.relationships, rels);
        assert_eq!(occ_rect(&h, "T2 2").unwrap().height(), 26.0);
        // V23 (v1.6): « Modifier le lien » opens normally: the missing
        // side reads « <inconnu> », the right table is « T2 2 » with
        // T2's fields; cancelled, nothing changed.
        let rel = rels.iter().find(|r| r.right == c).unwrap().id;
        dlg(&mut h).open_relationship(rel);
        h.run_steps(4);
        assert!(rel_shown(&h));
        assert_eq!(dlg(&mut h).alert, None);
        let pair = format!("k = {}", l("<inconnu>", "<unknown>"));
        assert!(h.query_by_label(&pair).is_some(), "no row « {pair} »");
        assert!(h.query_all_by_label("T2 2").next().is_some());
        assert!(h.query_all_by_label("t2f").next().is_some(), "T2's fields");
        h.get_all_by_label(l("Annuler", "Cancel"))
            .last()
            .unwrap()
            .click();
        h.run_steps(4);
        assert!(!rel_shown(&h));
        assert_eq!(dlg(&mut h).db.relationships, rels);
    }

    /// An occurrence of the dialog's working copy by name.
    fn occ(h: &mut Harness<'_, App>, name: &str) -> fmp12::graph::TableOccurrence {
        let d = dlg(h);
        d.db.occurrences
            .iter()
            .find(|o| o.name == name)
            .unwrap()
            .clone()
    }

    /// SCH-04 §2.7: the top-right button cycles 0 → 1 → 2 → 0, the box
    /// drawn shorter (key rows, then the name only); a box clicked,
    /// collapsed or moved comes to the front (order 1), drawn on top.
    #[test]
    fn graph_state_cycles_and_front() {
        let mut h = harness();
        let first = dlg(&mut h).db.tables[0].id;
        dlg(&mut h)
            .edit(move |ed| {
                ed.add_occurrence(first, "B")?;
                ed.add_occurrence(first, "C")
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        let a = dlg(&mut h).db.occurrences[0].name.clone();
        // New occurrences at the front (§2.6): C, B, then the first.
        assert_eq!((occ(&mut h, "C").order, occ(&mut h, "B").order), (1, 2));
        assert_eq!(occ(&mut h, &a).order, 3);
        let full = occ_rect(&h, "B").unwrap().height();
        let button = format!("{} B", l("afficher", "display"));
        let mut heights = Vec::new();
        for want in [1, 2, 0] {
            click(&mut h, &button);
            let b = occ(&mut h, "B");
            assert_eq!((b.state, b.order), (want, 1), "state {want}");
            // The stored height stays the full box's.
            assert_eq!(b.height, 111.0);
            heights.push(occ_rect(&h, "B").unwrap().height());
        }
        assert_eq!(heights, [26.0, 26.0, full]);
        // A click on the first occurrence brings it to the front.
        h.get_by_label(&format!("occurrence {a}")).click();
        h.run_steps(4);
        let order: Vec<u32> = ["B", "C"].map(|n| occ(&mut h, n).order).to_vec();
        assert_eq!((occ(&mut h, &a).order, order), (1, vec![2, 3]));
        // Drawn back to front: the front box's widget comes last.
        let names: Vec<String> = h
            .get_all_by_role(egui::accesskit::Role::Group)
            .filter_map(|n| {
                n.accesskit_node()
                    .label()
                    .filter(|l| l.starts_with("occurrence "))
            })
            .collect();
        assert_eq!(names.last().unwrap(), &format!("occurrence {a}"));
    }

    /// SCH-04 §2.7, G06: a box moved and resized and a state set are
    /// written on OK and read back when the dialog and the file are
    /// opened again; the zoom typed is not kept (100 %).
    #[test]
    fn graph_boxes_saved_zoom_not() {
        let mut h = harness();
        let p = std::env::temp_dir().join(format!("bc_mdb_graph_{}.fmp12", std::process::id()));
        std::fs::write(&p, h.state().doc.as_ref().unwrap().file.bytes()).unwrap();
        h.state_mut().doc.as_mut().unwrap().path = Some(p.clone());
        let first = dlg(&mut h).db.tables[0].id;
        dlg(&mut h)
            .edit(move |ed| ed.add_occurrence(first, "B"))
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        let b0 = occ(&mut h, "B");
        // Moved by the header, then resized by the corner.
        let r = occ_rect(&h, "B").unwrap();
        let head = r.left_top() + egui::vec2(40.0, 10.0);
        drag(&mut h, head, head + egui::vec2(20.0, 30.0));
        let r = occ_rect(&h, "B").unwrap();
        drag(
            &mut h,
            r.max - egui::vec2(3.0, 3.0),
            r.max + egui::vec2(37.0, 38.0),
        );
        let b = occ(&mut h, "B");
        let moved = (b.left - b0.left, b.top - b0.top, b.width, b.height);
        assert!(
            (moved.0 - 20.0).abs() < 4.0
                && (moved.1 - 30.0).abs() < 4.0
                && (moved.2 - 171.0).abs() < 4.0
                && (moved.3 - 152.0).abs() < 4.0,
            "{moved:?}"
        );
        let a = dlg(&mut h).db.occurrences[0].name.clone();
        click(&mut h, &format!("{} {a}", l("afficher", "display")));
        dlg(&mut h).graph.zoom = Some("75".into());
        h.run_steps(2);
        click(&mut h, "OK");
        assert!(h.state().manage_db.is_none(), "{:?}", h.state().error);
        h.state_mut().open_manage_database();
        h.run_steps(4);
        click(&mut h, l("Liens", "Relationships"));
        let kept = |o: &fmp12::graph::TableOccurrence| (o.left, o.top, o.width, o.height, o.state);
        assert_eq!(kept(&occ(&mut h, "B")), kept(&b));
        assert_eq!(occ(&mut h, &a).state, 1);
        assert_eq!(dlg(&mut h).graph.zoom.as_deref(), Some("100"));
        drop(h);
        let file = fmp12::File::open(&p).unwrap();
        let tos = fmp12::graph::table_occurrences(&file).unwrap();
        let on_disk = tos.iter().find(|o| o.name == "B").unwrap();
        assert_eq!(kept(on_disk), kept(&b));
        let _ = std::fs::remove_file(p);
    }

    /// The Liens tab at Manage Database's 714 × 484 size, « Modifier le
    /// lien » at its own (OK, the pairs, both field lists, both option
    /// columns side by side, nothing scrolled away) and its « Tri ».
    #[test]
    fn rel_dialog_fits() {
        for fr in [true, false] {
            i18n::set_french(Some(fr));
            rel_dialog_fits_in();
        }
        i18n::set_french(None);
    }

    fn rel_dialog_fits_in() {
        let mut h = harness();
        let first = dlg(&mut h).db.tables[0].id;
        let field = |name: &str| FieldSpec::new(name, DataType::Text);
        let rel = dlg(&mut h)
            .edit(move |ed| {
                let k = ed.add_field(first, &field("Clé primaire"))?;
                let (t3, t3_to, _) = ed.add_table("T3")?;
                let by = ed.add_field(t3, &field("Créé par"))?;
                let occ2 = ed.add_occurrence(first, "fnd 2")?;
                for i in 0..15 {
                    ed.add_occurrence(first, &format!("o{i}"))?;
                }
                let rel = ed.add_relationship(&RelationshipSpec::equal(occ2, k, t3_to, by))?;
                // Boxes showing their names only: the graph behind the
                // dialog shows no field name of its own.
                for o in ed.names().occurrences {
                    ed.set_occurrence_box(o.id, [o.left, o.top, o.width, o.height], 2)?;
                }
                Ok(rel)
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        // The page (VIS-03 [11, 61, 694, 407], 10 px in) shows the buttons.
        let md = client(&h, "manage_database");
        let page =
            egui::Rect::from_min_size(md.min + egui::vec2(10.0, 30.0), egui::vec2(694.0, 407.0))
                .shrink(10.0);
        for b in [
            l("Ajouter une table", "Add Table"),
            l("Ajouter un lien", "Add Relationship"),
            l("Modifier", "Edit Relationship"),
        ] {
            all_in(&h, b, page);
        }
        dlg(&mut h).rel_sel = Some(rel);
        h.run_steps(1);
        click(&mut h, l("Modifier", "Edit Relationship"));
        assert!(rel_shown(&h));
        let c = client(&h, "md_rel_edit");
        assert_eq!(c.size(), egui::Vec2::from(REL_SIZE));
        let ok = h.get_all_by_label("OK").last().unwrap().rect();
        assert!(c.contains_rect(ok), "OK {ok:?} outside {c:?}");
        let body = egui::Rect::from_min_max(c.min, egui::pos2(c.right(), ok.top()));
        all_in(&h, "Clé primaire = Créé par", body);
        all_in(&h, "Clé primaire", body);
        all_in(&h, "Créé par", body);
        for label in [
            l(
                "Permettre la création d'enregistrements via ce lien",
                "Allow creation of records in this table via this relationship",
            ),
            l(
                "Supprimer les enreg. liés de cette table quand un enreg. est supprimé de l'autre table",
                "Delete related records in this table when a record is deleted in the other table",
            ),
            l("Trier les enregistrements", "Sort records"),
        ] {
            let v = all_in(&h, label, body);
            assert_eq!(v.len(), 2, "{label}");
            assert!(v[0].right() < v[1].left(), "{label}: side by side");
        }
        // « Tri ».
        h.get_all_by_label(l("Trier les enregistrements", "Sort records"))
            .last()
            .unwrap()
            .click();
        h.run_steps(4);
        let c = client(&h, "md_rel_sort");
        let ok = h.get_all_by_label("OK").last().unwrap().rect();
        assert!(c.contains_rect(ok), "Tri OK {ok:?} outside {c:?}");
        let body = egui::Rect::from_min_max(c.min, egui::pos2(c.right(), ok.top()));
        for label in [
            "Créé par",
            crate::browse::t("Move"),
            crate::browse::t("Descending order"),
        ] {
            assert!(
                h.get_all_by_label(label)
                    .any(|n| body.contains_rect(n.rect())),
                "Tri: {label}"
            );
        }
    }

    fn rel_edit<'a>(h: &'a mut Harness<'_, App>) -> &'a mut RelEdit {
        dlg(h).rel_edit.as_mut().unwrap()
    }

    /// G23–G28 (APP-05 v1.1 §2.4.1): « Modifier le lien » on an existing
    /// relationship, then the flags and sort it writes (SCH-04 §2.3) and
    /// a related record created through it.
    #[test]
    fn edit_relationship() {
        let mut h = harness_dt(0.02);
        let first = dlg(&mut h).db.tables[0].id;
        let field = |name: &str| FieldSpec::new(name, DataType::Text);
        let (occ2, t3_to, [k, t, k3, by]) = dlg(&mut h)
            .edit(move |ed| {
                let k = ed.add_field(first, &field("Clé primaire"))?;
                let t = ed.add_field(first, &field("t"))?;
                let (t3, t3_to, _) = ed.add_table("T3")?;
                let k3 = ed.add_field(t3, &field("Clé primaire"))?;
                let by = ed.add_field(t3, &field("Créé par"))?;
                let occ2 = ed.add_occurrence(first, "fnd 2")?;
                ed.add_relationship(&RelationshipSpec::equal(occ2, k, t3_to, k3))?;
                Ok((occ2, t3_to, [k, t, k3, by]))
            })
            .unwrap();
        click(&mut h, l("Liens", "Relationships"));
        // G23: a double-click on the relationship; both Table menus greyed.
        let row = "fnd 2::Clé primaire = T3::Clé primaire";
        // (Long after the last click: three quick ones make a triple click.)
        h.run_steps(20);
        h.get_by_label(row).click();
        h.get_by_label(row).click();
        h.run_steps(4);
        assert!(rel_shown(&h));
        assert!(rel_edit(&mut h).id.is_some());
        for to in ["fnd 2", "T3"] {
            assert!(
                h.query_all_by_value(to)
                    .any(|n| n.accesskit_node().is_disabled()),
                "{to} menu greyed"
            );
        }
        // G24: `t ≠ Créé par` twice: « ET t ≠ Créé par » twice, no message.
        let pair = l("ET t ≠ Créé par", "AND t ≠ Créé par");
        {
            let e = rel_edit(&mut h);
            (e.lf, e.op, e.rf) = (t, JoinOp::NotEqual, by);
        }
        h.run_steps(1);
        click(&mut h, l("Ajouter", "Add"));
        click(&mut h, l("Ajouter", "Add"));
        assert_eq!(h.query_all_by_label(pair).count(), 2);
        assert!(alert(&mut h).is_none());
        // G25: the first pair selected loads it; Modifier after a change.
        click(&mut h, "Clé primaire = Clé primaire");
        {
            let e = rel_edit(&mut h);
            assert_eq!((e.lf, e.op, e.rf), (k, JoinOp::Equal, k3));
        }
        assert!(disabled(&h, l("Modifier", "Change")));
        rel_edit(&mut h).op = JoinOp::Less;
        h.run_steps(1);
        assert!(!disabled(&h, l("Modifier", "Change")));
        click(&mut h, l("Modifier", "Change"));
        assert!(h.query_by_label("Clé primaire < Clé primaire").is_some());
        // G26: Dupliquer the second pair (appended), Supprimer the third.
        h.get_all_by_label(pair).next().unwrap().click();
        h.run_steps(4);
        click(&mut h, l("Dupliquer", "Duplicate"));
        assert_eq!(rel_edit(&mut h).spec.predicates.len(), 4);
        rel_edit(&mut h).select(2);
        h.run_steps(1);
        click(&mut h, l("Supprimer", "Delete"));
        let ops: Vec<JoinOp> = rel_edit(&mut h)
            .spec
            .predicates
            .iter()
            .map(|p| p.op)
            .collect();
        assert_eq!(ops, [JoinOp::Less, JoinOp::NotEqual, JoinOp::NotEqual]);
        assert!(alert(&mut h).is_none() && dlg(&mut h).ask.is_none());
        // G27: « Permettre la création… » greyed on both sides.
        let create = l(
            "Permettre la création d'enregistrements via ce lien",
            "Allow creation of records in this table via this relationship",
        );
        let greyed: Vec<bool> = h
            .get_all_by_label(create)
            .map(|n| n.accesskit_node().is_disabled())
            .collect();
        assert_eq!(greyed, [true, true]);
        // G28: « Trier les enregistrements » (T3) opens « Tri » at once;
        // Annuler leaves it unchecked.
        let sort = l("Trier les enregistrements", "Sort records");
        h.get_all_by_label(sort).last().unwrap().click();
        h.run_steps(4);
        assert!(shown(&h, crate::browse::t("Sort Order")));
        click(&mut h, l("Annuler", "Cancel"));
        assert!(!shown(&h, crate::browse::t("Sort Order")));
        assert!(rel_edit(&mut h).spec.right_options.sort.is_empty());
        // Checked again, a key and OK: the sort is kept.
        h.get_all_by_label(sort).last().unwrap().click();
        h.run_steps(4);
        rel_edit(&mut h).sort.as_mut().unwrap().1.order = vec![(by, SortOrder::Descending)];
        click(&mut h, "OK");
        assert_eq!(rel_edit(&mut h).spec.right_options.sort, [(by, true)]);
        // Back to the `=` pair only: creation and delete on T3; OK, no message.
        {
            let e = rel_edit(&mut h);
            e.spec.predicates.truncate(1);
            e.spec.predicates[0].op = JoinOp::Equal;
            e.sel = None;
        }
        h.run_steps(20);
        h.get_all_by_label(create).last().unwrap().click();
        h.run_steps(20);
        h.get_all_by_label(l(
            "Supprimer les enreg. liés de cette table quand un enreg. est supprimé de l'autre table",
            "Delete related records in this table when a record is deleted in the other table",
        ))
        .last()
        .unwrap()
        .click();
        h.run_steps(4);
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        assert!(dlg(&mut h).rel_edit.is_none());
        click(&mut h, "OK");
        let d = h.state_mut().doc.as_mut().unwrap();
        let r = &d.db.relationships[0];
        assert!(r.right_cascade_create() && r.right_cascade_delete());
        assert!(!r.left_cascade_create() && !r.left_cascade_delete());
        assert_eq!(r.right_sort.len(), 1);
        // SCH-04 §2.3: flags 0x01 | 0x10 | 0x40 in the definition's last byte.
        assert_eq!(r.raw.last(), Some(&0x51));
        // The creation flag lets a portal add a related record.
        let rec = d.db.new_record(first).unwrap();
        d.db.set_values(first, rec, &[(k, "7".into())]);
        let made = d.db.new_related_record(occ2, rec, t3_to, true);
        assert!(made.is_some());
        assert_eq!(d.db.related(occ2, rec, t3_to).len(), 1);
        assert!(d.db.new_related_record(t3_to, 0, occ2, true).is_none());
    }

    /// G14: Annuler → Supprimer discards every change; reopened, the file
    /// is as it was.
    #[test]
    fn cancel_discards() {
        let mut h = harness();
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        create(&mut h, "x", Ty::Text);
        click(&mut h, "Tables");
        dlg(&mut h).table_name = "T2".into();
        h.run_steps(1);
        click(&mut h, l("Créer", "Create"));
        assert_eq!(dlg(&mut h).db.tables.len(), 2);
        // The dialog's own Annuler (the first one drawn).
        h.get_all_by_label(l("Annuler", "Cancel"))
            .next()
            .unwrap()
            .click();
        h.run_steps(12);
        assert_eq!(dlg(&mut h).ask, Some(Ask::CancelAll));
        assert!(shown(&h, cancel_all_message()));
        click(&mut h, l("Annuler", "Cancel"));
        assert!(h.state().manage_db.is_some());
        h.get_all_by_label(l("Annuler", "Cancel"))
            .next()
            .unwrap()
            .click();
        h.run_steps(12);
        click(&mut h, l("Supprimer", "Delete"));
        assert!(h.state().manage_db.is_none());
        let d = h.state().doc.as_ref().unwrap();
        assert_eq!(d.db.tables.len(), 1);
        assert!(d.db.tables[0].fields.is_empty());
        assert_eq!(d.file.bytes(), bytes.as_slice());
        assert!(!h.state().dirty);
        h.state_mut().open_manage_database();
        h.run_steps(2);
        // APP-05 v1.2 §2.6: back on Tables, the tab it was left on.
        assert_eq!(dlg(&mut h).tab, Tab::Tables);
        click(&mut h, l("Rubriques", "Fields"));
        assert!(shown(&h, l("0 rubrique", "0 field")));
    }

    /// Book p.150-151: Copier / Coller of a field (Rubriques) and of a
    /// table (Tables) within the file; OK pastes them into the file too.
    #[test]
    fn copy_paste_fields_and_tables() {
        let mut h = harness();
        create(&mut h, "nf1", Ty::Number);
        click(&mut h, l("Copier", "Copy"));
        click(&mut h, l("Coller", "Paste"));
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        let n = names(&mut h);
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(selected(&mut h).as_ref(), n.last());
        let d = dlg(&mut h);
        assert_eq!(d.field(d.field_sel.unwrap()).map(Ty::of), Some(Ty::Number));
        dlg(&mut h).then(Then::Tab(Tab::Tables));
        h.run_steps(2);
        let t = dlg(&mut h).db.tables[0].id;
        dlg(&mut h).select_table(t);
        h.run_steps(1);
        click(&mut h, l("Copier", "Copy"));
        click(&mut h, l("Coller", "Paste"));
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        assert_eq!(dlg(&mut h).db.tables.len(), 2);
        click(&mut h, "OK");
        assert!(h.state().manage_db.is_none(), "{:?}", h.state().error);
        let db = &h.state().doc.as_ref().unwrap().db;
        assert_eq!(db.tables.len(), 2);
        assert!(db.tables.iter().all(|t| t.fields.len() == 2));
    }

    /// A file on disk: Manage Database's OK writes the schema at once.
    /// The app is then dropped without closing (as if killed): the field
    /// is in the file.
    #[test]
    fn ok_writes_the_file() {
        let mut h = harness();
        let p = std::env::temp_dir().join(format!("bc_mdb_ok_{}.fmp12", std::process::id()));
        std::fs::write(&p, h.state().doc.as_ref().unwrap().file.bytes()).unwrap();
        h.state_mut().doc.as_mut().unwrap().path = Some(p.clone());
        create(&mut h, "Kept", Ty::Text);
        click(&mut h, "OK");
        assert!(h.state().manage_db.is_none());
        assert!(!h.state().dirty, "{:?}", h.state().error);
        drop(h);
        let file = fmp12::File::open(&p).unwrap();
        let db = Database::load(&file).unwrap();
        assert!(db.tables[0].field_by_name("Kept").is_some());
        let _ = std::fs::remove_file(p);
    }

    /// APP-14 B03/B04: Create › Blank writes the file at once; its one
    /// table is named after the file, with the five standard fields, and
    /// Manage Database opens on Fields.
    #[test]
    fn blank_file_named_at_creation() {
        let dir = std::env::temp_dir().join(format!("bc_app14_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("Z3.fmp12");
        let mut app = App::default();
        app.create_blank_at(&p).unwrap();
        assert!(p.exists(), "{:?}", app.error);
        assert_eq!(app.doc.as_ref().unwrap().name, "Z3");
        let dlg = app.manage_db.as_ref().unwrap();
        assert_eq!(dlg.tab, Tab::Fields);
        assert_eq!(dlg.db.tables.len(), 1);
        let t = &dlg.db.tables[0];
        assert_eq!((t.id, t.name.as_str()), (dlg.table, "Z3"));
        let got: Vec<_> = t.fields.iter().map(|f| f.name.clone()).collect();
        let want: Vec<_> = standard_fields().into_iter().map(|f| f.name).collect();
        assert_eq!((got.len(), got), (5, want));
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// APP-14 v1.1 §2.3: `2024 Sales #1` is not a good table name, so the
    /// table and its layout are both « Table », with the 5 fields.
    #[test]
    fn blank_file_odd_name_gives_table() {
        let dir = std::env::temp_dir().join(format!("bc_app14b_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("2024 Sales #1.fmp12");
        let mut app = App::default();
        app.create_blank_at(&p).unwrap();
        let dlg = app.manage_db.as_ref().unwrap();
        assert_eq!(dlg.tab, Tab::Fields);
        assert_eq!(dlg.db.tables[0].name, "Table");
        assert_eq!(dlg.db.tables[0].fields.len(), 5);
        let d = app.doc.as_ref().unwrap();
        assert_eq!(d.name, "2024 Sales #1");
        assert_eq!(d.layouts[0].name, "Table");
        assert_eq!(crate::launch::blank_table_name("Z3"), "Z3");
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// APP-05 v1.2 §2.6: Rubriques in a fresh file, then the tab it was
    /// left on, after Annuler and after OK.
    #[test]
    fn reopens_on_last_tab() {
        let mut h = harness();
        assert_eq!(dlg(&mut h).tab, Tab::Fields);
        click(&mut h, "Tables");
        click(&mut h, l("Annuler", "Cancel"));
        assert!(h.state().manage_db.is_none());
        h.state_mut().open_manage_database();
        h.run_steps(4);
        assert_eq!(dlg(&mut h).tab, Tab::Tables);
        click(&mut h, l("Liens", "Relationships"));
        click(&mut h, "OK");
        assert!(h.state().manage_db.is_none());
        h.state_mut().open_manage_database();
        h.run_steps(4);
        assert_eq!(dlg(&mut h).tab, Tab::Relationships);
    }

    /// APP-02 §2.2 (A01, A05): bit `8000` of the file options, on in a
    /// new file, gives a new table the standard fields; off, none.
    #[test]
    fn default_fields_file_option() {
        let mut h = harness();
        for (on, name) in [(true, "With"), (false, "Without")] {
            let d = dlg(&mut h);
            let mut b = d.file.bytes().to_vec();
            let mut o = fmp12::triggers::file_options(&b).unwrap().unwrap();
            if on {
                assert_eq!(o.flags.word(), 0x8403, "A01");
            }
            o.flags.default_fields = on;
            fmstore::file_options::write_file_options(&mut b, &o, Default::default()).unwrap();
            d.file = d.file.replaced(b).unwrap();
            click(&mut h, "Tables");
            dlg(&mut h).table_name = name.into();
            h.run_steps(1);
            click(&mut h, l("Créer", "Create"));
            let d = dlg(&mut h);
            let t = d.db.table(d.table_sel.unwrap()).unwrap();
            assert_eq!(t.fields.len(), if on { 5 } else { 0 }, "{name}");
        }
    }

    /// The task's scenario: Create › Blank, a table, fields of every
    /// kind, an auto-enter serial; OK; a record shows the serial and the
    /// calculation.
    #[test]
    fn create_table_and_fields() {
        let mut h = harness();
        click(&mut h, "Tables");
        dlg(&mut h).table_name = "Invoices".into();
        h.run_steps(1);
        click(&mut h, l("Créer", "Create"));
        assert!(alert(&mut h).is_none());
        let tid = dlg(&mut h).table_sel.unwrap();
        click(&mut h, l("Rubriques", "Fields"));
        dlg(&mut h).table = tid;
        h.run_steps(1);
        create(&mut h, "Label", Ty::Text);
        create(&mut h, "Amount", Ty::Number);
        create(&mut h, "Due", Ty::Date);
        create(&mut h, "Id", Ty::Number);
        // Id: auto-enter serial through Options….
        let id = dlg(&mut h).field_sel.unwrap();
        click(&mut h, l("Options...", "Options…"));
        click(&mut h, l("Numéro de série", "Serial number"));
        assert_eq!(
            dlg(&mut h)
                .options
                .as_ref()
                .unwrap()
                .spec
                .auto_enter
                .serial
                .as_deref(),
            Some("1")
        );
        click(&mut h, "OK");
        assert!(dlg(&mut h).options.is_none());
        // A calculation: Créer opens its options.
        create(&mut h, "Double", Ty::Calc);
        {
            let o = dlg(&mut h).options.as_mut().unwrap();
            o.spec.field_type = FieldType::Calculated {
                formula: "Amount * 2".into(),
                stored: true,
                context: None,
                skip_empty: true,
            };
            o.spec.data_type = DataType::Number;
        }
        h.run_steps(1);
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        assert!(shown(&h, l("Calcul - Nombre", "Calculation - Number")));
        // A summary: Total of Amount.
        let amount = dlg(&mut h).field_by("Amount");
        create(&mut h, "SumAmount", Ty::Summary);
        if let Some(FieldType::Summary { field, .. }) =
            dlg(&mut h).options.as_mut().map(|o| &mut o.spec.field_type)
        {
            *field = amount;
        }
        h.run_steps(1);
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        click(&mut h, "OK");
        let left = h
            .state()
            .manage_db
            .as_ref()
            .map(|d| (d.alert.clone(), d.ask, d.options.is_some()));
        assert!(left.is_none(), "{left:?}");

        let d = h.state_mut().doc.as_mut().unwrap();
        let t = d.db.tables.iter().find(|t| t.id == tid).unwrap();
        let kinds: Vec<(&str, FieldKind, DataType)> = t
            .fields
            .iter()
            .skip(5)
            .map(|f| (f.name.as_str(), f.kind, f.data_type))
            .collect();
        assert_eq!(
            kinds,
            [
                ("Label", FieldKind::Normal, DataType::Text),
                ("Amount", FieldKind::Normal, DataType::Number),
                ("Due", FieldKind::Normal, DataType::Date),
                ("Id", FieldKind::Normal, DataType::Number),
                ("Double", FieldKind::Calculated, DataType::Number),
                ("SumAmount", FieldKind::Summary, DataType::Number),
            ]
        );
        let double = t.fields.iter().find(|f| f.name == "Double").unwrap().id;
        let key = t.fields[0].id;
        let r = d.db.new_record(tid).unwrap();
        d.db.set_values(tid, r, &[(amount, "21".into())]);
        assert_eq!(d.db.value(tid, r, id).to_text(), "1");
        assert_eq!(d.db.value(tid, r, double).to_text(), "42");
        assert_eq!(d.db.value(tid, r, key).to_text().len(), 36, "UUID key");
    }

    /// Opens the combo box showing `value`.
    fn open_combo(h: &mut Harness<'_, App>, value: &str) {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|n| n.accesskit_node().value().as_deref() == Some(value))
            .unwrap()
            .click();
        h.run_steps(4);
    }

    /// The calculation field of `h`'s open options dialog.
    fn calc_of<'a>(h: &'a mut Harness<'_, App>) -> (&'a mut String, &'a mut Option<u32>) {
        match &mut dlg(h).options.as_mut().unwrap().spec.field_type {
            FieldType::Calculated {
                formula, context, ..
            } => (formula, context),
            _ => panic!("not a calculation"),
        }
    }

    /// SCH-03 v1.3 O39–O43: the occurrences `fnd`, `C`, `D`, `H` of one
    /// table; the context menu by name, `D` chosen and stored; the syntax
    /// errors' messages and selections; no suggestion list.
    #[test]
    fn sch03_calculation_dialog() {
        let mut h = harness();
        let t = dlg(&mut h).table;
        let first = dlg(&mut h).context(t);
        dlg(&mut h).edit(move |ed| ed.rename_occurrence(first, "fnd"));
        for n in ["C", "D", "H"] {
            dlg(&mut h).edit(move |ed| ed.add_occurrence(t, n)).unwrap();
        }
        let d = dlg(&mut h)
            .db
            .occurrences
            .iter()
            .find(|o| o.name == "D")
            .unwrap()
            .id;
        h.run_steps(2);
        create(&mut h, "cx3", Ty::Calc);
        assert!(shown(&h, l("Calcul “cx3”", "Specify Calculation “cx3”")));
        // O40: the context menu lists C, D, fnd, H; fnd by default.
        assert_eq!(*calc_of(&mut h).1, None);
        open_combo(&mut h, "fnd");
        let names = ["C", "D", "fnd", "H"];
        let listed: Vec<String> = h
            .query_all(egui_kittest::kittest::by())
            .filter_map(|n| n.accesskit_node().label())
            .filter(|n| names.contains(&n.as_str()))
            .collect();
        assert_eq!(listed, names);
        // O39: `1`, context D, result Number: `05` key `04` = 03 D00003.
        h.get_all_by_label("D").last().unwrap().click();
        h.run_steps(4);
        assert_eq!(*calc_of(&mut h).1, Some(d));
        assert!(shown(&h, l("Table active (“D”)", "Current Table (“D”)")));
        // The field list's table menu: the context, then its headings.
        open_combo(&mut h, l("Table active (“D”)", "Current Table (“D”)"));
        for s in [
            l("Tables liées", "Related Tables"),
            l("Tables non liées", "Unrelated Tables"),
            l("<Aucune>", "<None>"),
            l("Gérer les liens…", "Manage Relationships…"),
        ] {
            assert!(h.query_by_label(s).is_some(), "{s}");
        }
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        // O41: Gauche is no function; the check stops there (zz unread).
        *calc_of(&mut h).0 = "Gauche ( \"abc\" ; 2 ) & Abs ( zz )".into();
        h.run_steps(1);
        click(&mut h, "OK");
        assert_eq!(
            alert(&mut h).as_deref(),
            Some("Cette fonction n'existe pas.")
        );
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none());
        // Gauche selected: an operator replaces it.
        h.get_by_label("+").click();
        h.run_steps(4);
        assert_eq!(calc_of(&mut h).0, "+ ( \"abc\" ; 2 ) & Abs ( zz )");
        // O42: `1 2`: an operator expected, `2` selected.
        *calc_of(&mut h).0 = "1 2".into();
        h.run_steps(1);
        click(&mut h, "OK");
        assert_eq!(
            alert(&mut h).as_deref(),
            Some("Entrez ici un opérateur (+, -, *, …).")
        );
        click(&mut h, "OK");
        h.get_by_label("+").click();
        h.run_steps(4);
        assert_eq!(calc_of(&mut h).0, "1 +");
        // O43: `Gau` typed: no suggestion list.
        *calc_of(&mut h).0 = String::new();
        h.run_steps(1);
        h.get_by_label(l("Formule", "Formula")).click();
        h.run_steps(2);
        for c in ["G", "a", "u"] {
            h.get_by_label(l("Formule", "Formula")).type_text(c);
            h.run_steps(2);
        }
        assert_eq!(calc_of(&mut h).0, "Gau");
        let suggested = h
            .query_all(egui_kittest::kittest::by().label_contains("Gau"))
            .count();
        assert_eq!(suggested, 0);
        // O39 again: `1` from D, Number, stored.
        *calc_of(&mut h).0 = "1".into();
        dlg(&mut h).options.as_mut().unwrap().spec.data_type = DataType::Number;
        h.run_steps(1);
        click(&mut h, "OK");
        assert!(alert(&mut h).is_none(), "{:?}", alert(&mut h));
        let cx3 = dlg(&mut h).field_by("cx3");
        let f = dlg(&mut h).field(cx3).unwrap().clone();
        assert_eq!(f.context, d);
        assert_eq!(fmp12::graph::to_ref(&[3, 0xD0, 0, 3]), Some(d));
        let w = |i: usize| u16::from_be_bytes([f.def.options[2 * i], f.def.options[2 * i + 1]]);
        assert_eq!(w(0), 0x0202, "calculation, Number");
        assert_eq!(w(4) & 0x0002, 0, "stored");
        assert_eq!(w(5), 0, "no field referenced: no 0020");
        // Read back: the dialog shows D again.
        click(&mut h, l("Options...", "Options…"));
        assert_eq!(*calc_of(&mut h).1, Some(d));
        assert!(shown(&h, l("Table active (“D”)", "Current Table (“D”)")));
    }

    /// The field types' shortcuts (SCH-03 §2.7): Ctrl+T/N/D/I/M/R/L/S.
    #[test]
    fn sch03_type_shortcuts() {
        let mut h = harness();
        for (k, ty) in [
            (egui::Key::N, Ty::Number),
            (egui::Key::T, Ty::Text),
            (egui::Key::D, Ty::Date),
            (egui::Key::I, Ty::Time),
            (egui::Key::M, Ty::Timestamp),
            (egui::Key::R, Ty::Container),
            (egui::Key::L, Ty::Calc),
            (egui::Key::S, Ty::Summary),
        ] {
            h.key_press_modifiers(egui::Modifiers::COMMAND, k);
            h.run_steps(1);
            assert_eq!(dlg(&mut h).ty, ty);
        }
    }

    /// Auto-enter and validation Specify... open Specify Calculation's
    /// panes: the field search filters, custom functions are listed in
    /// their category, operators replace the formula's selection.
    #[test]
    fn specify_calculation_dialog() {
        let mut h = harness();
        create(&mut h, "Amount", Ty::Number);
        create(&mut h, "Alpha", Ty::Text);
        create(&mut h, "n", Ty::Text);
        dlg(&mut h)
            .db
            .custom_functions
            .list
            .push(fmp12::custom_functions::CustomFunction {
                id: 1,
                name: "Twice".into(),
                params: vec!["x".into()],
                ..Default::default()
            });
        click(&mut h, l("Options...", "Options…"));
        let specify = l("Définir...", "Specify...");
        h.get_all_by_label(specify).next().unwrap().click();
        h.run_steps(12);
        assert!(shown(&h, l("Indiquer le calcul", "Specify Calculation")));
        fn opts<'a>(h: &'a mut Harness<'_, App>) -> &'a mut Options {
            dlg(h).options.as_mut().unwrap()
        }
        assert_eq!(opts(&mut h).define, Some(0));
        // The field search keeps what is typed and filters the list.
        let alpha = h.query_all_by_label("Alpha").count();
        let search = l("Rechercher rub.", "Search fields");
        h.get_by_label(search).click();
        h.run_steps(2);
        h.get_by_label(search).type_text("am");
        h.run_steps(4);
        assert_eq!(opts(&mut h).find, "am");
        assert_eq!(h.query_all_by_label("Alpha").count(), alpha - 1);
        // Custom functions, in their own category.
        assert!(
            h.query_by_label(l("Fonctions personnalisées", "Custom Functions"))
                .is_some()
        );
        assert!(h.query_by_label("Twice ( x )").is_some());
        // An operator goes in at the cursor, not at the end …
        opts(&mut h).draft = "Amount".into();
        h.run_steps(1);
        h.get_by_label(l("Formule", "Formula")).click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Home);
        h.run_steps(2);
        h.get_by_label("+").click();
        h.run_steps(4);
        assert_eq!(opts(&mut h).draft, "+Amount");
        // … and replaces the selection (the cursor after it: « Amount »).
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::End);
        h.run_steps(2);
        h.get_by_label("&").click();
        h.run_steps(4);
        assert_eq!(opts(&mut h).draft, "+&");
        click(&mut h, "OK");
        let o = opts(&mut h);
        assert_eq!(o.define, None);
        assert_eq!(o.spec.auto_enter.calculation.as_deref(), Some("+&"));
        // Validation's Specify... opens the same dialog; Cancel keeps it.
        o.page = 1;
        o.spec.validation.calculation = Some("1".into());
        h.run_steps(4);
        h.get_all_by_label(specify).next().unwrap().click();
        h.run_steps(12);
        assert_eq!(opts(&mut h).define, Some(2));
        assert!(
            h.query_by_label(l("Rechercher rub.", "Search fields"))
                .is_some()
        );
        opts(&mut h).draft = "2".into();
        click(&mut h, l("Annuler", "Cancel"));
        let o = opts(&mut h);
        assert_eq!(
            (o.define, o.spec.validation.calculation.as_deref()),
            (None, Some("1"))
        );
        // A selection taken in one formula is not reused in the next one:
        // the operator goes at the end of « x > 0 », not over « x > ».
        o.spec.auto_enter.calculation = Some("Amount * 2".into());
        o.page = 0;
        h.run_steps(4);
        h.get_all_by_label(specify).next().unwrap().click();
        h.run_steps(12);
        h.get_by_label(l("Formule", "Formula")).click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Home);
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::End);
        h.run_steps(2);
        click(&mut h, l("Annuler", "Cancel"));
        let o = opts(&mut h);
        o.page = 1;
        o.spec.validation.calculation = Some("x > 0".into());
        h.run_steps(4);
        h.get_all_by_label(specify).next().unwrap().click();
        h.run_steps(12);
        h.get_by_label("+").click();
        h.run_steps(4);
        assert_eq!(opts(&mut h).draft, "x > 0+");
    }

    /// G22: an open record is committed when the dialog opens, its value
    /// kept.
    #[test]
    fn open_record_committed() {
        let mut h = harness();
        create(&mut h, "n", Ty::Text);
        click(&mut h, "OK");
        let app = h.state_mut();
        let t = app.table().unwrap();
        let d = app.doc.as_mut().unwrap();
        let f = d.db.tables.iter().find(|x| x.id == t).unwrap().fields[0].id;
        let r = d.db.new_record(t).unwrap();
        d.db.set_values(t, r, &[(f, "v".into())]);
        app.editing = Some((t, r));
        app.open_manage_database();
        assert!(app.editing.is_none());
        assert!(app.manage_db.is_some());
        app.manage_db = None;
        let d = app.doc.as_ref().unwrap();
        assert_eq!(d.db.value(t, r, f).to_text(), "v");
    }

    /// APP-05's French texts, word for word.
    #[test]
    fn french_messages() {
        i18n::set_french(Some(true));
        assert_eq!(
            empty_name_message(),
            "Vous devez indiquer un nom ne comportant pas plus de 100 caractères pour cet élément."
        );
        assert_eq!(
            message(&EditError::Exists("t".into()), false),
            "Le nom “t” est déjà utilisé. Veuillez indiquer un nom unique."
        );
        assert_eq!(
            message(&EditError::Exists("T2".into()), true),
            "Ce nom est déjà utilisé. Veuillez indiquer un nom unique."
        );
        assert_eq!(
            cancel_all_message(),
            "Souhaitez-vous supprimer TOUTES les modifications apportées dans cette boîte de dialogue aux tables, aux rubriques et aux liens ?"
        );
        let names: Vec<String> = standard_fields().into_iter().map(|f| f.name).collect();
        assert_eq!(
            names,
            [
                "Clé primaire",
                "Horodatage de création",
                "Créé par",
                "Horodatage de modification",
                "Modifié par"
            ]
        );
        i18n::set_french(None);
    }

    #[test]
    fn odd_names() {
        assert!(odd_name("a+b"));
        assert!(odd_name("x AND y"));
        assert!(odd_name("a::b"));
        assert!(odd_name("1abc"));
        assert!(odd_name(".a"));
        assert!(odd_name("Left"));
        assert!(!odd_name("Horodatage de création"));
    }

    // ---- files FileMaker made -----------------------------------------

    /// FileMaker-made files on this machine, copied first (never opened
    /// in place): the analyst's `vis.fmp12` and three Claris templates.
    /// Empty where they are absent (CI): the tests then check nothing.
    fn filemaker_files() -> Vec<(String, Vec<u8>)> {
        let tpl = r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates";
        let paths = [
            crate::visual_tests::analyse_dir()
                .unwrap_or_default()
                .join("visual")
                .join("vis.fmp12")
                .display()
                .to_string(),
            format!(r"{tpl}\Contacts\fr.fmp12"),
            format!(r"{tpl}\Assets\fr.fmp12"),
            format!(r"{tpl}\Content_Management\en.fmp12"),
        ];
        // One folder per call: the tests run in parallel and would copy
        // over each other's files while they are read.
        static CALL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = CALL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("bc_mdb_fm_{}_{n}", std::process::id()));
        let mut out = Vec::new();
        for (i, p) in paths.iter().enumerate() {
            let copy = dir.join(format!("{i}.fmp12"));
            if std::fs::create_dir_all(&dir).is_err() || std::fs::copy(p, &copy).is_err() {
                eprintln!("{p} absent, skipped");
                continue;
            }
            out.push((p.clone(), std::fs::read(&copy).unwrap()));
        }
        let _ = std::fs::remove_dir_all(dir);
        out
    }

    /// The app with `bytes` open as the browser opens a file (its bytes,
    /// no path), Manage Database open.
    fn harness_file(bytes: Vec<u8>) -> Harness<'static, App> {
        let mut app = App::default();
        app.open("fm".into(), bytes);
        assert!(app.doc.is_some(), "{:?}", app.error);
        let mut h = Harness::builder()
            .with_size([1200.0, 1000.0])
            .with_step_dt(0.25)
            .with_context_setup(|ctx| {
                ctx.add_font_provider(std::sync::Arc::new(
                    egui_system_font_provider::SystemFontProvider::new(),
                ));
            })
            .build_eframe(move |cc| {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
                app
            });
        h.run_steps(2);
        h.state_mut().open_manage_database();
        h.run_steps(4);
        assert!(h.state().manage_db.is_some(), "{:?}", h.state().error);
        h
    }

    /// The user's report: on a FileMaker-made file every table showed
    /// « 0 rubriques », the Fields tab nothing and the graph « ? ». Each
    /// table shows its fields and records, each list its fields, each
    /// relationship its fields' names.
    #[test]
    fn filemaker_files_show_their_fields() {
        for (path, bytes) in filemaker_files() {
            let mut h = harness_file(bytes);
            let d = dlg(&mut h);
            assert!(d.unread.is_empty(), "{path}");
            let tables: Vec<(u32, String, usize, usize)> =
                d.db.tables
                    .iter()
                    .map(|t| (t.id, t.name.clone(), t.fields.len(), t.records.len()))
                    .collect();
            assert!(tables.iter().all(|t| t.2 > 0), "{path}: {tables:?}");
            click(&mut h, "Tables");
            for (_, name, f, r) in &tables {
                let s = lf(
                    format!("{f} rubriques, {r} enregistrements"),
                    format!("{f} fields, {r} records"),
                );
                assert!(shown(&h, &s), "{path}: {name}: {s}");
            }
            click(&mut h, l("Rubriques", "Fields"));
            for (id, name, f, _) in &tables {
                dlg(&mut h).table = *id;
                h.run_steps(2);
                assert_eq!(names(&mut h).len(), *f, "{path}: {name}");
                let s = lf(format!("{f} rubriques"), format!("{f} fields"));
                assert!(shown(&h, &s), "{path}: {name}: {s}");
                let first = dlg(&mut h).listed()[0].name.clone();
                assert!(shown(&h, &first), "{path}: {name}: {first}");
            }
            click(&mut h, l("Liens", "Relationships"));
            let d = dlg(&mut h);
            for r in &d.db.relationships {
                for p in &r.predicates {
                    for (to, f) in [(r.left, p.left_field), (r.right, p.right_field)] {
                        let t = d.db.table_of(to).unwrap();
                        assert!(t.fields.iter().any(|x| x.id == f), "{path}: {r:?}");
                    }
                }
            }
            assert!(h.query_all_by_label("?").next().is_none(), "{path}");
        }
    }

    /// OK without a change writes nothing: the same bytes.
    #[test]
    fn filemaker_files_ok_unchanged() {
        for (path, bytes) in filemaker_files() {
            let mut h = harness_file(bytes);
            let before = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
            click(&mut h, "OK");
            assert!(h.state().manage_db.is_none(), "{path}");
            assert!(!h.state().dirty, "{path}");
            let d = h.state().doc.as_ref().unwrap();
            assert!(d.file.bytes() == before.as_slice(), "{path}");
        }
    }

    /// A field added on a FileMaker-made file: OK keeps every table,
    /// field, occurrence and relationship, as read back from the bytes.
    #[test]
    fn filemaker_files_ok_keeps_the_rest() {
        for (path, bytes) in filemaker_files() {
            let old = Database::load(&fmp12::File::from_bytes(bytes.clone()).unwrap()).unwrap();
            let mut h = harness_file(bytes);
            create(&mut h, "Ajoutée", Ty::Text);
            assert_eq!(alert(&mut h), None, "{path}");
            click(&mut h, "OK");
            assert!(
                h.state().manage_db.is_none(),
                "{path}: {:?}",
                h.state().error
            );
            let d = h.state().doc.as_ref().unwrap();
            let new = Database::load(&d.file).unwrap();
            assert_eq!(lost(&old, &new, &[]), None, "{path}");
            assert!(
                new.tables
                    .iter()
                    .any(|t| t.field_by_name("Ajoutée").is_some())
            );
            for t in &old.tables {
                let n = new.table(t.id).unwrap();
                for f in &t.fields {
                    let g = n.fields.iter().find(|x| x.id == f.id).unwrap();
                    assert_eq!(
                        (&g.name, &g.def.options),
                        (&f.name, &f.def.options),
                        "{path}"
                    );
                }
            }
            for r in &old.relationships {
                let n = new.relationships.iter().find(|x| x.id == r.id).unwrap();
                assert_eq!(n.raw, r.raw, "{path}");
            }
        }
    }

    /// The vis fixture (two tables, a relationship), saved and opened as
    /// a file.
    fn vis_bytes() -> Vec<u8> {
        crate::visual_tests::vis_file()
    }

    /// A table whose fields could not be read (none, though a
    /// relationship uses them): the dialog says so and refuses to change
    /// it; other tables can still be changed, and OK keeps it whole.
    #[test]
    fn unread_table_refused() {
        let mut app = App::default();
        app.open("vis".into(), vis_bytes());
        // As the user's file read: the table, its occurrence, no fields.
        let d = app.doc.as_mut().unwrap();
        let clients = d.db.tables[0].id;
        d.db.tables[0].fields.clear();
        let mut h = Harness::builder()
            .with_size([1200.0, 1000.0])
            .with_step_dt(0.25)
            .build_eframe(move |cc| {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
                app
            });
        h.run_steps(2);
        h.state_mut().open_manage_database();
        h.run_steps(4);
        assert_eq!(dlg(&mut h).unread, BTreeSet::from([clients]));
        let fields_unread = l(
            "Les rubriques de cette table n'ont pas pu être lues : elle ne peut pas être modifiée.",
            "The fields of this table could not be read: it cannot be changed.",
        );
        dlg(&mut h).table = clients;
        h.run_steps(2);
        assert!(shown(&h, fields_unread));
        // A field added to it: refused, nothing changed.
        create(&mut h, "Nouvelle", Ty::Text);
        let a = alert(&mut h).unwrap_or_default();
        assert!(a.contains("Clients"), "{a}");
        assert!(!dlg(&mut h).changed);
        dlg(&mut h).alert = None;
        // Renamed: refused too.
        click(&mut h, "Tables");
        let shown_unread = lf(
            "rubriques illisibles, 2 enregistrements".into(),
            "fields unreadable, 2 records".into(),
        );
        assert!(shown(&h, &shown_unread));
        dlg(&mut h).select_table(clients);
        dlg(&mut h).table_name = "Autre".into();
        assert!(!dlg(&mut h).rename_table(true));
        assert!(alert(&mut h).is_some());
        assert!(!dlg(&mut h).changed);
        dlg(&mut h).alert = None;
        dlg(&mut h).table_name = "Clients".into();
        // The other table: changed; OK keeps Clients' fields.
        let factures = dlg(&mut h).db.tables[1].id;
        click(&mut h, l("Rubriques", "Fields"));
        dlg(&mut h).table = factures;
        create(&mut h, "Remise", Ty::Number);
        assert_eq!(alert(&mut h), None);
        click(&mut h, "OK");
        assert!(h.state().manage_db.is_none(), "{:?}", h.state().error);
        let d = h.state().doc.as_ref().unwrap();
        let db = Database::load(&d.file).unwrap();
        let names: Vec<&str> = db.tables[0]
            .fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["Nom", "Id", "NomMaj"]);
        assert!(db.tables[1].field_by_name("Remise").is_some());
    }

    /// The working copy has no records (the dialog still counts them); OK
    /// makes the same edits on the whole file: a deleted field's values
    /// leave the records, the others stay.
    #[test]
    fn ok_edits_the_whole_file() {
        let mut app = App::default();
        app.open("vis".into(), vis_bytes());
        let before = Database::load(&app.doc.as_ref().unwrap().file).unwrap();
        let bt = &before.tables[0];
        assert!(!bt.records.is_empty());
        app.open_manage_database();
        let mut dlg = app.manage_db.take().unwrap();
        let schema = fmp12::schema::tables(&dlg.file).unwrap();
        assert!(
            fmp12::schema::records(&dlg.file, &schema[0])
                .unwrap()
                .is_empty()
        );
        assert_eq!(dlg.db.tables[0].records.len(), bt.records.len());
        let (t, gone, kept) = (bt.id, bt.fields[2].id, bt.fields[0].id);
        dlg.edit(move |ed| ed.delete_field(t, gone)).unwrap();
        dlg.deleted.push(Gone::Field(t, gone));
        dlg.edit(move |ed| ed.add_field(t, &FieldSpec::new("Ajout", DataType::Text)))
            .unwrap();
        app.commit_manage_database(&dlg).unwrap();
        let after = Database::load(&app.doc.as_ref().unwrap().file).unwrap();
        let at = &after.tables[0];
        assert_eq!(at.records.len(), bt.records.len());
        assert!(at.field(gone).is_none() && at.field_by_name("Ajout").is_some());
        for (a, b) in bt.records.iter().zip(&at.records) {
            assert!(!b.values.contains_key(&gone));
            assert_eq!(a.values.get(&kept), b.values.get(&kept));
        }
    }

    /// OK refuses a working copy that lost what the user did not delete.
    #[test]
    fn lost_items_found() {
        let file = fmp12::File::from_bytes(vis_bytes()).unwrap();
        let before = Database::load(&file).unwrap();
        let (t, f) = (before.tables[0].id, before.tables[0].fields[0].id);
        let mut after = before.clone();
        after.tables[0].fields.remove(0);
        assert_eq!(lost(&before, &after, &[]), Some("« Clients::Nom »".into()));
        assert_eq!(lost(&before, &after, &[Gone::Field(t, f)]), None);
        let mut after = before.clone();
        after.tables.remove(1);
        assert!(lost(&before, &after, &[]).is_some());
        let mut after = before.clone();
        after.tables[1].records.clear();
        assert!(lost(&before, &after, &[]).is_some());
        let mut after = before.clone();
        after.relationships.clear();
        assert!(lost(&before, &after, &[]).is_some());
        let r = before.relationships[0].id;
        assert_eq!(lost(&before, &after, &[Gone::Relationship(r)]), None);
    }

    /// A file whose leaf chain stops early (its last sector out of reach,
    /// as a reading that finds table names and no fields): Manage
    /// Database does not open on a copy that would drop that sector, and
    /// the file is not rewritten.
    #[test]
    fn unreachable_sectors_not_rewritten() {
        let bytes = vis_bytes();
        let f = fmp12::File::from_bytes(bytes.clone()).unwrap();
        let leaves: Vec<u32> = f.leaves().iter().map(|s| s.id).collect();
        let mut cut = bytes;
        // fmstore's « previous » link (offset 8) leads to the next keys.
        let at = leaves[leaves.len() - 2] as usize * 4096 + 8;
        cut[at..at + 4].copy_from_slice(&[0; 4]);
        let mut app = App::default();
        app.open("cut".into(), cut.clone());
        app.open_manage_database();
        assert!(app.manage_db.is_none());
        assert!(
            app.error
                .as_deref()
                .unwrap_or("")
                .contains("cannot be read")
        );
        assert!(app.doc.as_ref().unwrap().file.bytes() == cut.as_slice());
    }

    impl Dialog {
        fn field_by(&self, name: &str) -> u32 {
            self.listed()
                .iter()
                .find(|f| f.name == name)
                .map_or(0, |f| f.id)
        }
    }
}
