//! APP-15 §2.1: Tools › Database Design Report…, the dialog and the
//! report: HTML (an overview, a frameset, a navigation page and a detail
//! page per file, linked by FileMaker's anchors) or XML (UTF-16, a
//! summary and one `<file>_fmp12.xml` per file).
//!
//! ponytail: the report carries what BaseCraft reads of a file; the
//! options FileMaker lists that the spec does not detail (field option
//! attributes, privilege set options, layout and menu options, theme
//! styles) are left out of it.

// The browser build has no file system: the files are not written there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use eframe::egui;
use engine::Database;
use fmp12::schema::FieldKind;
use fmp12::scripts::Script;

use crate::wpf::{self, at};
use crate::{App, i18n};

fn l(fr: &'static str, en: &'static str) -> &'static str {
    if i18n::french() { fr } else { en }
}

/// « Inclure au rapport » (§2.1.1, the seven items read; 🔸 the rest of
/// the list), all checked at first.
pub const INCLUDE: [(&str, &str); 7] = [
    ("Accès au fichier", "File Access"),
    ("Comptes", "Accounts"),
    ("Fonctions", "Custom Functions"),
    ("Jeux de menus personnalisés", "Custom Menu Sets"),
    ("Liens", "Relationships"),
    ("Listes de valeurs", "Value Lists"),
    ("Menus personnalisés", "Custom Menus"),
];
const FILE_ACCESS: usize = 0;
const ACCOUNTS: usize = 1;
const FUNCTIONS: usize = 2;
const MENU_SETS: usize = 3;
const RELATIONSHIPS: usize = 4;
const VALUE_LISTS: usize = 5;
const MENUS: usize = 6;

/// The dialog's state (§2.1.1).
pub struct Dialog {
    /// The open files with full access: name, checked.
    pub files: Vec<(String, bool)>,
    pub include: [bool; 7],
    pub xml: bool,
    pub auto_open: bool,
}

/// One file of the report.
pub struct Model<'a> {
    /// The file name without its extension (`R5`).
    pub name: String,
    /// Its folder, ending with the separator.
    pub folder: String,
    pub db: &'a Database,
    /// The layouts with their objects (folders left out).
    pub layouts: &'a [fmp12::layouts::Layout],
    pub scripts: &'a [Script],
    /// The file as saved, for the clipboard forms of objects and steps.
    pub bytes: Vec<u8>,
    pub extended: Vec<fmp12::security::ExtendedPrivilege>,
    pub menus: BTreeMap<u32, fmstore::menus::Menu>,
    pub sets: BTreeMap<u32, fmstore::menus::MenuSet>,
    pub sources: usize,
}

/// What the report holds, and how.
pub struct Options {
    pub include: [bool; 7],
    pub fr: bool,
    /// Creation date and time, as the system shows them.
    pub date: String,
    pub time: String,
}

fn h(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// An XML attribute value.
fn a(s: &str) -> String {
    h(s).replace('\n', "&#10;").replace('\r', "&#13;")
}

const DOCTYPE: &str = "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\" \"http://www.w3.org/TR/html4/loose.dtd\">";

/// BaseCraft's own style sheet (FileMaker's is not reproduced).
const CSS: &str = "body { font-family: sans-serif; font-size: 10pt; }\n\
table { border-collapse: collapse; margin-bottom: 12px; }\n\
th, td { border: 1px solid #bbb; padding: 2px 6px; text-align: left; vertical-align: top; }\n\
th { background: #e6e6e6; }\n\
.nav a { display: block; }\n\
.group { font-weight: bold; margin-top: 6px; }\n";

fn title(fr: bool) -> &'static str {
    // BaseCraft's name where FileMaker's is (never another product's).
    if fr {
        "Rapport Sur La Structure Des Bases De Données BaseCraft"
    } else {
        "BaseCraft Database Design Report"
    }
}

fn page(title: &str, body: &str) -> String {
    format!(
        "{DOCTYPE}\n<html>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\">\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"Styles.css\">\n</head>\n<body>\n{body}</body>\n</html>\n",
        h(title)
    )
}

/// The section anchors of the navigation (§2.1.2), with their entries;
/// `None`: an unlinked group title. The index of [`INCLUDE`] that turns
/// the entry off, if any.
const NAV: [(&str, &str, &str, Option<usize>); 17] = [
    (
        "valFileOptionOverviewSectionAnchor_",
        "Options de présentation/fichier",
        "Overview/File Options",
        None,
    ),
    ("valTablesSectionAnchor_", "Tables", "Tables", None),
    ("valFieldsSectionAnchor_", "Rubriques", "Fields", None),
    (
        "valBaseDirectoriesSectionAnchor_",
        "Répertoires de base",
        "Base Directories",
        None,
    ),
    ("", "Liens", "Relationships", Some(RELATIONSHIPS)),
    (
        "valRelationshipsSectionAnchor_",
        "Occurrences de tables",
        "Table Occurrences",
        Some(RELATIONSHIPS),
    ),
    (
        "valDetailsSectionAnchor_",
        "Détails",
        "Details",
        Some(RELATIONSHIPS),
    ),
    ("valLayoutsSectionAnchor_", "Modèles", "Layouts", None),
    (
        "valValueListsSectionAnchor_",
        "Listes de valeurs",
        "Value Lists",
        Some(VALUE_LISTS),
    ),
    ("valScriptsSectionAnchor_", "Scripts", "Scripts", None),
    ("", "Sécurité", "Security", None),
    (
        "valAccountsSectionAnchor_",
        "Comptes",
        "Accounts",
        Some(ACCOUNTS),
    ),
    (
        "valPrivilegeSetsSectionAnchor_",
        "Ensembles d'autorisations d'accès",
        "Privilege Sets",
        None,
    ),
    (
        "valExtendedPrivilegesSectionAnchor_",
        "Autorisations étendues",
        "Extended Privileges",
        None,
    ),
    (
        "valFileAccessSectionAnchor_",
        "Accès aux fichiers",
        "File Access",
        Some(FILE_ACCESS),
    ),
    (
        "valCustomMenuSetsSectionAnchor_",
        "Jeux de menus personnalisés",
        "Custom Menu Sets",
        Some(MENU_SETS),
    ),
    (
        "valCustomMenusSectionAnchor_",
        "Menus personnalisés",
        "Custom Menus",
        Some(MENUS),
    ),
];

impl Model<'_> {
    fn layouts(&self) -> impl Iterator<Item = &fmp12::layouts::Layout> {
        self.layouts.iter().filter(|l| l.table_occurrence != 0)
    }
    fn scripts(&self) -> impl Iterator<Item = &Script> {
        self.scripts
            .iter()
            .filter(|s| !s.is_folder() && !s.is_separator())
    }
    fn functions(&self) -> usize {
        self.db
            .custom_functions
            .list
            .iter()
            .filter(|f| f.kind == fmp12::custom_functions::Kind::Function)
            .count()
    }
    fn occ_name(&self, to: u32) -> String {
        self.db
            .occurrences
            .iter()
            .find(|o| o.id == to)
            .map_or_else(|| to.to_string(), |o| o.name.clone())
    }
    fn base_of(&self, to: u32) -> Option<u32> {
        self.db.table_of(to).map(|t| t.id)
    }
    fn field_name(&self, to: u32, f: u32) -> String {
        self.db
            .table_of(to)
            .and_then(|t| t.field(f))
            .map_or_else(|| f.to_string(), |f| f.name.clone())
    }
    /// A calculation in the application's language (§2.1.3).
    fn calc(&self, src: &str, fr: bool) -> String {
        if fr {
            crate::fr_names::display(src)
        } else {
            src.to_string()
        }
    }
    fn names(&self) -> script::text::Names<'_> {
        script::text::Names {
            db: self.db,
            scripts: self.scripts,
        }
    }
    /// The overview counts, in the overview's column order, with the
    /// anchor each links to (`""`: the frameset alone).
    fn counts(&self) -> [(usize, &'static str); 12] {
        let d = self.db;
        [
            (d.tables.len(), "valTablesSectionAnchor_"),
            (d.relationships.len(), "valRelationshipsSectionAnchor_"),
            (self.layouts().count(), "valLayoutsSectionAnchor_"),
            (d.value_lists.len(), "valValueListsSectionAnchor_"),
            (self.scripts().count(), "valScriptsSectionAnchor_"),
            (d.accounts.len(), "valAccountsSectionAnchor_"),
            (d.privilege_sets.len(), "valPrivilegeSetsSectionAnchor_"),
            (self.extended.len(), "valExtendedPrivilegesSectionAnchor_"),
            // 🔸 no section anchor given for these two.
            (self.functions(), ""),
            (self.sources, ""),
            (self.sets.len(), "valCustomMenuSetsSectionAnchor_"),
            (self.menus.len(), "valCustomMenusSectionAnchor_"),
        ]
    }
}

// ------------------------------------------------------------------ HTML

/// The HTML report saved as `<stem>.html`: (path relative to the folder,
/// content) of every file written (§2.1.2, D02).
pub fn html(stem: &str, models: &[Model<'_>], o: &Options) -> Vec<(String, Vec<u8>)> {
    let fr = o.fr;
    let fe = |f: &'static str, e: &'static str| if fr { f } else { e };
    let mut out = Vec::new();
    let mut b = String::new();
    let _ = writeln!(b, "<h1>{}</h1>", h(title(fr)));
    let _ = writeln!(
        b,
        "<p>{} {} {} {}</p>",
        fe("Rapport créé :", "Report created:"),
        h(&o.date),
        fe("à", "at"),
        h(&o.time)
    );
    let _ = writeln!(
        b,
        "<h2>{}</h2>",
        fe("Présentation du rapport", "Report Overview")
    );
    b += "<table>\n<tr>";
    for (fr_, en) in [
        ("Nom du fichier", "File Name"),
        ("Tables", "Tables"),
        ("Liens", "Relationships"),
        ("Modèles", "Layouts"),
        ("Listes de valeurs", "Value Lists"),
        ("Scripts", "Scripts"),
        ("Comptes", "Accounts"),
        ("Ensembles d'autorisations d'accès", "Privilege Sets"),
        ("Autorisations étendues", "Extended Privileges"),
        ("Fonctions personnalisées", "Custom Functions"),
        ("Sources de données", "Data Sources"),
        ("Jeux de menus personnalisés", "Custom Menu Sets"),
        ("Menus personnalisés", "Custom Menus"),
    ] {
        let _ = write!(b, "<th>{}</th>", h(fe(fr_, en)));
    }
    b += "</tr>\n";
    for m in models {
        let index = format!("./{}_ddr/index.html", m.name);
        let _ = write!(
            b,
            "<tr><td><a href=\"{}\">{}.fmp12</a></td>",
            h(&index),
            h(&m.name)
        );
        for (n, anchor) in m.counts() {
            let href = if anchor.is_empty() {
                index.clone()
            } else {
                format!("{index}?{anchor}")
            };
            let _ = write!(b, "<td><a href=\"{}\">{n}</a></td>", h(&href));
        }
        b += "</tr>\n";
    }
    b += "</table>\n";
    out.push((format!("{stem}.html"), page(title(fr), &b).into_bytes()));
    out.push(("Styles.css".into(), CSS.as_bytes().to_vec()));
    for m in models {
        let dir = format!("{}_ddr", m.name);
        let f = &m.name;
        // The frameset opens the detail page at the anchor after `?`.
        let frameset = format!(
            "{DOCTYPE}\n<html>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\">\n<title>{}</title>\n<script type=\"text/javascript\">\nvar a = location.search.substring(1);\ndocument.write('<frameset cols=\"150,*\"><frame src=\"{n}_n.html\" name=\"nav\"><frame src=\"{n}.html' + (a ? '#' + a : '') + '\" name=\"main\"></frameset>');\n</script>\n</head>\n<noscript><frameset cols=\"150,*\"><frame src=\"{n}_n.html\" name=\"nav\"><frame src=\"{n}.html\" name=\"main\"></frameset></noscript>\n</html>\n",
            h(title(fr)),
            n = h(f)
        );
        out.push((format!("{dir}/index.html"), frameset.into_bytes()));
        let mut nav = format!(
            "<div class=\"nav\">\n<a href=\"../{}.html\" target=\"_top\">{}</a>\n",
            h(stem),
            fe("Retour à la présentation", "Back to Overview")
        );
        for (anchor, fr_, en, inc) in NAV {
            if inc.is_some_and(|i| !o.include[i]) {
                continue;
            }
            if anchor.is_empty() {
                let _ = writeln!(nav, "<div class=\"group\">{}</div>", h(fe(fr_, en)));
            } else {
                let _ = writeln!(
                    nav,
                    "<a href=\"{}.html#{anchor}\" target=\"main\">{}</a>",
                    h(f),
                    h(fe(fr_, en))
                );
            }
        }
        nav += "</div>\n";
        out.push((
            format!("{dir}/{f}_n.html"),
            page(title(fr), &nav).into_bytes(),
        ));
        out.push((
            format!("{dir}/{f}.html"),
            page("", &detail(m, o)).into_bytes(),
        ));
        out.push((format!("{dir}/Styles.css"), CSS.as_bytes().to_vec()));
    }
    out
}

fn anchor(name: &str) -> String {
    format!("<a name=\"{}\"></a>", h(name))
}

fn table(b: &mut String, head: &[&str], rows: &[Vec<String>]) {
    b.push_str("<table>\n<tr>");
    for c in head {
        let _ = write!(b, "<th>{}</th>", h(c));
    }
    b.push_str("</tr>\n");
    for r in rows {
        b.push_str("<tr>");
        for c in r {
            let _ = write!(b, "<td>{c}</td>");
        }
        b.push_str("</tr>\n");
    }
    b.push_str("</table>\n");
}

fn yes(b: bool, fr: bool) -> String {
    match (b, fr) {
        (true, true) => "Oui",
        (false, true) => "Non",
        (true, false) => "Yes",
        (false, false) => "No",
    }
    .into()
}

/// A layout object's anchor (§2.1.2): its type and bounds, 7 decimals.
pub fn object_anchor(ty: &str, b: &fmp12::layouts::Bounds) -> String {
    format!(
        "{ty}{:.7}{:.7}{:.7}{:.7}LayoutObjectAnchor_",
        b.top, b.left, b.bottom, b.right
    )
}

fn rel_name(m: &Model<'_>, r: &fmp12::graph::Relationship) -> String {
    format!("{}={}", m.occ_name(r.left), m.occ_name(r.right))
}

fn op(o: fmp12::graph::JoinOp) -> &'static str {
    use fmp12::graph::JoinOp::*;
    match o {
        Equal => "=",
        NotEqual => "≠",
        Less => "<",
        LessOrEqual => "≤",
        Greater => ">",
        GreaterOrEqual => "≥",
        Cartesian => "×",
        Unknown(_) => "?",
    }
}

/// Whether a layout object belongs to a group of « Objets de modèle ».
type ObjTest = dyn Fn(&fmp12::layouts::LayoutObject) -> bool;

/// The detail page of one file (§2.1.2), every section in one page.
fn detail(m: &Model<'_>, o: &Options) -> String {
    let fr = o.fr;
    let fe = |f: &'static str, e: &'static str| if fr { f } else { e };
    let inc = |i: usize| o.include[i];
    let db = m.db;
    let mut b = String::new();
    // 1. The file overview.
    b += &anchor("valFileOptionOverviewSectionAnchor_");
    let _ = writeln!(b, "<h2>{}</h2>", fe("Présentation", "Overview"));
    let c = m.counts();
    let rows: Vec<Vec<String>> = [
        (fe("Tables", "Tables"), c[0].0.to_string()),
        (fe("Liens", "Relationships"), c[1].0.to_string()),
        (fe("Modèles", "Layouts"), c[2].0.to_string()),
        (fe("Scripts", "Scripts"), c[4].0.to_string()),
        (fe("Listes de valeurs", "Value Lists"), c[3].0.to_string()),
        (
            fe("Fonctions personnalisées", "Custom Functions"),
            c[8].0.to_string(),
        ),
        (fe("Comptes", "Accounts"), c[5].0.to_string()),
        (
            fe("Ensembles d'autorisations d'accès", "Privilege Sets"),
            c[6].0.to_string(),
        ),
        (
            fe("Autorisations étendues", "Extended Privileges"),
            c[7].0.to_string(),
        ),
        (fe("Accès aux fichiers", "File Access"), "0 / 0".into()),
        (
            fe("Sources de données FileMaker", "FileMaker Data Sources"),
            c[9].0.to_string(),
        ),
        (
            fe("Sources de données ODBC", "ODBC Data Sources"),
            "0".into(),
        ),
        (
            fe("Jeux de menus personnalisés", "Custom Menu Sets"),
            c[10].0.to_string(),
        ),
        (
            fe("Menus personnalisés", "Custom Menus"),
            c[11].0.to_string(),
        ),
    ]
    .into_iter()
    .map(|(k, v)| vec![h(k), v])
    .collect();
    table(
        &mut b,
        &[fe("Élément", "Item"), fe("Nombre", "Count")],
        &rows,
    );
    let _ = writeln!(b, "<h3>{}</h3>", fe("Options de fichier", "File Options"));
    let rows = vec![
        vec![
            h(fe(
                "Jeu de menus personnalisés par défaut",
                "Default custom menu set",
            )),
            h(fe("[Menus standard]", "[Standard Menus]")),
        ],
        vec![
            h(fe("Thème par défaut", "Default theme")),
            h(db.themes.first().map_or("", |x| x.name.as_str())),
        ],
        vec![
            h(fe("Version minimale autorisée", "Minimum allowed version")),
            "12.0".into(),
        ],
    ];
    table(
        &mut b,
        &[fe("Option", "Option"), fe("Valeur", "Value")],
        &rows,
    );
    // 2. Tables, then fields.
    b += &anchor("valTablesSectionAnchor_");
    let _ = writeln!(b, "<h2>{}</h2>", fe("Tables", "Tables"));
    let rows: Vec<Vec<String>> = db
        .tables
        .iter()
        .map(|x| {
            let occ: Vec<String> = db
                .occurrences
                .iter()
                .filter(|o| o.base_table == x.id)
                .map(|o| h(&o.name))
                .collect();
            vec![
                format!("{}{}", anchor(&format!("{}TableAnchor_", x.id)), h(&x.name)),
                x.fields.len().to_string(),
                x.records.len().to_string(),
                occ.join("<br>"),
            ]
        })
        .collect();
    table(
        &mut b,
        &[
            fe("Nom de table", "Table Name"),
            fe("Rubriques", "Fields"),
            fe("Enregistrements", "Records"),
            fe("Occurrences", "Occurrences"),
        ],
        &rows,
    );
    b += &anchor("valFieldsSectionAnchor_");
    let _ = writeln!(b, "<h2>{}</h2>", fe("Rubriques", "Fields"));
    let names = m.names();
    let steps: Vec<(u32, &str, String)> = m
        .scripts()
        .map(|s| {
            let text: Vec<String> = s
                .steps
                .iter()
                .map(|st| script::text::step_text_in(st, &names, false))
                .collect();
            (s.id, s.name.as_str(), text.join("\n"))
        })
        .collect();
    for x in &db.tables {
        let _ = writeln!(
            b,
            "<h3>{} {} - {} {}</h3>",
            fe("Nom de table :", "Table Name:"),
            h(&x.name),
            x.fields.len(),
            fe("Rubriques", "Fields")
        );
        let occs: Vec<&fmp12::graph::TableOccurrence> = db
            .occurrences
            .iter()
            .filter(|o| o.base_table == x.id)
            .collect();
        let rows: Vec<Vec<String>> = x
            .fields
            .iter()
            .map(|f| {
                let mine = |to: u32, id: u32| id == f.id && m.base_of(to) == Some(x.id);
                let layouts: Vec<String> = m
                    .layouts()
                    .filter(|l| {
                        l.objects.iter().any(|ob| {
                            ob.field
                                .is_some_and(|(to, id, _)| mine((to & 0xFFF) as u32, id as u32))
                        })
                    })
                    .map(|l| format!("<a href=\"#{}LayoutAnchor_\">{}</a>", l.id, h(&l.name)))
                    .collect();
                let rels: Vec<String> = db
                    .relationships
                    .iter()
                    .filter(|r| {
                        r.predicates
                            .iter()
                            .any(|p| mine(r.left, p.left_field) || mine(r.right, p.right_field))
                    })
                    .map(|r| {
                        let n = rel_name(m, r);
                        format!("<a href=\"#{}RelationshipAnchor_\">{}</a>", h(&n), h(&n))
                    })
                    .collect();
                let refs: Vec<String> = occs
                    .iter()
                    .map(|o| format!("{}::{}", o.name, f.name))
                    .collect();
                let scripts: Vec<String> = steps
                    .iter()
                    .filter(|(_, _, s)| refs.iter().any(|r| s.contains(r.as_str())))
                    .map(|(id, n, _)| format!("<a href=\"#{id}ScriptAnchor_\">{}</a>", h(n)))
                    .collect();
                let lists: Vec<String> = db
                    .value_lists
                    .iter()
                    .filter(|v| match &v.source {
                        fmp12::valuelists::Source::Field {
                            to, field, second, ..
                        } => mine(*to, *field) || second.is_some_and(|(t2, f2)| mine(t2, f2)),
                        _ => false,
                    })
                    .map(|v| format!("<a href=\"#{}VLAnchor_\">{}</a>", v.id, h(&v.name)))
                    .collect();
                vec![
                    format!("{}{}", anchor(&format!("{}FieldAnchor_", f.id)), h(&f.name)),
                    h(&field_type(f, fr)),
                    field_options(m, f, fr)
                        .iter()
                        .map(|s| h(s))
                        .collect::<Vec<_>>()
                        .join("<br>"),
                    h(&f.def.comment),
                    layouts.join("<br>"),
                    rels.join("<br>"),
                    scripts.join("<br>"),
                    lists.join("<br>"),
                ]
            })
            .collect();
        table(
            &mut b,
            &[
                fe("Nom de rubrique", "Field Name"),
                fe("Type", "Type"),
                fe("Options", "Options"),
                fe("Commentaires", "Comments"),
                fe("Sur les modèles", "On Layouts"),
                fe("Dans les liens", "In Relationships"),
                fe("Dans les scripts", "In Scripts"),
                fe("Dans les listes de valeurs", "In Value Lists"),
            ],
            &rows,
        );
    }
    // 3. Base directories, relationships.
    b += &anchor("valBaseDirectoriesSectionAnchor_");
    let _ = writeln!(
        b,
        "<h2>{}</h2>",
        fe("Répertoires de base", "Base Directories")
    );
    table(&mut b, &[fe("Chemin", "Path")], &[vec![h(&db.base_folder)]]);
    if inc(RELATIONSHIPS) {
        b += &anchor("valRelationshipsSectionAnchor_");
        let _ = writeln!(
            b,
            "<h2>{}</h2>",
            fe("Occurrences de tables", "Table Occurrences")
        );
        let rows: Vec<Vec<String>> = db
            .occurrences
            .iter()
            .map(|o| {
                let base = db.table(o.base_table).map_or("", |x| x.name.as_str());
                vec![h(&o.name), h(base), format!("{}.fmp12", h(&m.name))]
            })
            .collect();
        table(
            &mut b,
            &[
                fe("Occurrence de table", "Table Occurrence"),
                fe("Table source", "Source Table"),
                fe("Fichier", "File"),
            ],
            &rows,
        );
        b += &anchor("valDetailsSectionAnchor_");
        let _ = writeln!(b, "<h2>{}</h2>", fe("Détails", "Details"));
        for r in &db.relationships {
            let n = rel_name(m, r);
            b += &anchor(&format!("{n}RelationshipAnchor_"));
            let _ = writeln!(b, "<h3>{} {}</h3>", fe("Lien :", "Relationship:"), h(&n));
            let side = |to: u32| {
                let base = m
                    .base_of(to)
                    .and_then(|id| db.table(id))
                    .map_or("", |x| x.name.as_str());
                vec![h(&m.occ_name(to)), h(base), format!("{}.fmp12", h(&m.name))]
            };
            table(
                &mut b,
                &[
                    fe("Occurrence de table", "Table Occurrence"),
                    fe("Table source", "Source Table"),
                    fe("Fichier", "File"),
                ],
                &[side(r.left), side(r.right)],
            );
            let rows: Vec<Vec<String>> = r
                .predicates
                .iter()
                .map(|p| {
                    vec![
                        h(&format!(
                            "{}::{}",
                            m.occ_name(r.left),
                            m.field_name(r.left, p.left_field)
                        )),
                        h(op(p.op)),
                        h(&format!(
                            "{}::{}",
                            m.occ_name(r.right),
                            m.field_name(r.right, p.right_field)
                        )),
                    ]
                })
                .collect();
            table(&mut b, &["", "", ""], &rows);
            let rows = vec![
                vec![
                    h(fe(
                        "Autoriser la création d'enregistrements via ce lien",
                        "Allow creation of records via this relationship",
                    )),
                    yes(r.left_cascade_create(), fr),
                    yes(r.right_cascade_create(), fr),
                ],
                vec![
                    h(fe(
                        "Supprimer les enregistrements liés lors de la suppression d'un enregistrement",
                        "Delete related records when a record is deleted",
                    )),
                    yes(r.left_cascade_delete(), fr),
                    yes(r.right_cascade_delete(), fr),
                ],
                vec![
                    h(fe("Trier des enregistrements", "Sort records")),
                    yes(!r.left_sort.is_empty(), fr),
                    yes(!r.right_sort.is_empty(), fr),
                ],
            ];
            table(
                &mut b,
                &[
                    fe("Options", "Options"),
                    &h(&m.occ_name(r.left)),
                    &h(&m.occ_name(r.right)),
                ],
                &rows,
            );
        }
    }
    // 4. Layouts.
    b += &anchor("valLayoutsSectionAnchor_");
    let _ = writeln!(b, "<h2>{}</h2>", fe("Modèles", "Layouts"));
    for x in m.layouts() {
        let _ = writeln!(
            b,
            "{}<a href=\"#{}LayoutAnchor_\">{}</a><br>",
            anchor(&format!("{}LayoutAnchor_toc", x.id)),
            x.id,
            h(&x.name)
        );
    }
    for x in m.layouts() {
        b += &anchor(&format!("{}LayoutAnchor_", x.id));
        let _ = writeln!(b, "<h3>{} {}</h3>", fe("Modèle :", "Layout:"), h(&x.name));
        let to = (x.table_occurrence & 0xFFF) as u32;
        table(
            &mut b,
            &[
                fe("Hiérarchie des modèles", "Layout Hierarchy"),
                fe("Table", "Table"),
            ],
            &[vec![h(&x.name), h(&m.occ_name(to))]],
        );
        let _ = writeln!(b, "<p>{}</p>", fe("Objets de modèle :", "Layout Objects:"));
        use fmp12::layouts::kind;
        let groups: [(&str, &str, &ObjTest); 4] = [
            ("Rubriques normales", "Normal Fields", &|o| {
                o.kind == kind::FIELD
            }),
            ("Rubriques de fusion", "Merge Fields", &|o| {
                o.kind == kind::TEXT && o.text.as_deref().is_some_and(|s| s.contains("<<"))
            }),
            ("Objets texte", "Text Objects", &|o| {
                o.kind == kind::TEXT && !o.text.as_deref().is_some_and(|s| s.contains("<<"))
            }),
            ("Objets graphiques", "Graphic Objects", &|o| {
                o.kind != kind::TEXT && o.kind != kind::FIELD
            }),
        ];
        for (gf, ge, is) in groups {
            let objs: Vec<&fmp12::layouts::LayoutObject> =
                x.objects.iter().filter(|o| is(o)).collect();
            if objs.is_empty() {
                continue;
            }
            let rows: Vec<Vec<String>> = objs
                .iter()
                .map(|o| {
                    let what = match (o.kind, o.field) {
                        (kind::FIELD, Some((to, f, _))) => {
                            let to = (to & 0xFFF) as u32;
                            format!("{}::{}", m.occ_name(to), m.field_name(to, f as u32))
                        }
                        _ => o.text.clone().unwrap_or_default(),
                    };
                    let mark = match o.kind {
                        kind::FIELD => anchor(&object_anchor("Field", &o.bounds)),
                        kind::TEXT => anchor(&object_anchor("Text", &o.bounds)),
                        _ => String::new(),
                    };
                    let bd = &o.bounds;
                    vec![
                        format!("{mark}{}", h(&what)),
                        format!("{}, {}, {}, {}", bd.top, bd.left, bd.bottom, bd.right),
                    ]
                })
                .collect();
            let _ = writeln!(b, "<h4>{}</h4>", h(fe(gf, ge)));
            table(
                &mut b,
                &[fe("Objet", "Object"), fe("Coordonnées", "Bounds")],
                &rows,
            );
        }
    }
    // 5. Value lists, scripts, security, menus, themes.
    if inc(VALUE_LISTS) {
        b += &anchor("valValueListsSectionAnchor_");
        let _ = writeln!(b, "<h2>{}</h2>", fe("Listes de valeurs", "Value Lists"));
        let rows: Vec<Vec<String>> = db
            .value_lists
            .iter()
            .map(|v| {
                let src = match &v.source {
                    fmp12::valuelists::Source::Custom(s) => s.replace('\r', "\n"),
                    fmp12::valuelists::Source::Field { to, field, .. } => {
                        format!("{}::{}", m.occ_name(*to), m.field_name(*to, *field))
                    }
                    _ => String::new(),
                };
                vec![
                    format!("{}{}", anchor(&format!("{}VLAnchor_", v.id)), h(&v.name)),
                    h(&src).replace('\n', "<br>"),
                ]
            })
            .collect();
        table(&mut b, &[fe("Nom", "Name"), fe("Source", "Source")], &rows);
    }
    b += &anchor("valScriptsSectionAnchor_");
    let _ = writeln!(b, "<h2>{}</h2>", fe("Scripts", "Scripts"));
    for s in m.scripts() {
        let _ = writeln!(
            b,
            "{}<a href=\"#{}ScriptAnchor_\">{}</a><br>",
            anchor(&format!("{}ScriptAnchor_toc", s.id)),
            s.id,
            h(&s.name)
        );
    }
    for s in m.scripts() {
        b += &anchor(&format!("{}ScriptAnchor_", s.id));
        let _ = writeln!(b, "<h3>{} {}</h3>", fe("Script :", "Script:"), h(&s.name));
        let ind = script::text::indents(&s.steps);
        let rows: Vec<Vec<String>> = s
            .steps
            .iter()
            .zip(ind)
            .map(|(st, i)| {
                let line = script::text::step_text_in(st, &names, fr);
                vec![format!(
                    "{}{}",
                    "&nbsp;&nbsp;&nbsp;&nbsp;".repeat(i),
                    h(&line)
                )]
            })
            .collect();
        table(&mut b, &[fe("Étapes de script", "Script Steps")], &rows);
    }
    let set_name = |id: u32| {
        db.privilege_sets
            .iter()
            .find(|p| p.id == id)
            .map_or(String::new(), |p| p.name.clone())
    };
    if inc(ACCOUNTS) {
        b += &anchor("valAccountsSectionAnchor_");
        let _ = writeln!(b, "<h2>{}</h2>", fe("Comptes", "Accounts"));
        let rows: Vec<Vec<String>> = db
            .accounts
            .iter()
            .map(|x| {
                vec![
                    format!(
                        "{}{}",
                        anchor(&format!("{}AccountAnchor_", x.id)),
                        h(&x.name)
                    ),
                    yes(x.active, fr),
                    format!(
                        "<a href=\"#{}PrivilegeSetAnchor_\">{}</a>",
                        x.privilege_set,
                        h(&set_name(x.privilege_set))
                    ),
                    h(&x.description),
                ]
            })
            .collect();
        table(
            &mut b,
            &[
                fe("Nom du compte", "Account Name"),
                fe("Actif", "Active"),
                fe("Ensemble d'autorisations", "Privilege Set"),
                fe("Description", "Description"),
            ],
            &rows,
        );
    }
    b += &anchor("valPrivilegeSetsSectionAnchor_");
    let _ = writeln!(
        b,
        "<h2>{}</h2>",
        fe("Ensembles d'autorisations d'accès", "Privilege Sets")
    );
    let rows: Vec<Vec<String>> = db
        .privilege_sets
        .iter()
        .map(|p| {
            vec![
                format!(
                    "{}{}",
                    anchor(&format!("{}PrivilegeSetAnchor_", p.id)),
                    h(&p.name)
                ),
                h(&p.description),
            ]
        })
        .collect();
    table(
        &mut b,
        &[fe("Nom", "Name"), fe("Description", "Description")],
        &rows,
    );
    b += &anchor("valExtendedPrivilegesSectionAnchor_");
    let _ = writeln!(
        b,
        "<h2>{}</h2>",
        fe("Autorisations étendues", "Extended Privileges")
    );
    let rows: Vec<Vec<String>> = m
        .extended
        .iter()
        .map(|e| {
            let sets: Vec<String> = e.sets.iter().map(|s| h(&set_name(*s))).collect();
            vec![
                format!(
                    "{}{}",
                    anchor(&format!("{}ExtendedPrivilegeAnchor_", e.id)),
                    h(&e.keyword)
                ),
                h(&e.description),
                sets.join("<br>"),
            ]
        })
        .collect();
    table(
        &mut b,
        &[
            fe("Mot-clé", "Keyword"),
            fe("Description", "Description"),
            fe("Ensembles d'autorisations", "Privilege Sets"),
        ],
        &rows,
    );
    if inc(FILE_ACCESS) {
        b += &anchor("valFileAccessSectionAnchor_");
        let _ = writeln!(b, "<h2>{}</h2>", fe("Accès aux fichiers", "File Access"));
        b += &anchor("valFileAccessInboundSectionAnchor_");
        let _ = writeln!(b, "<h3>{}</h3>", fe("Entrée", "Inbound"));
        table(&mut b, &[fe("Fichiers", "Files"), fe("Date", "Date")], &[]);
        b += &anchor("valFileAccessOutboundSectionAnchor_");
        let _ = writeln!(b, "<h3>{}</h3>", fe("Sortie", "Outbound"));
        table(&mut b, &[fe("Fichiers", "Files"), fe("Date", "Date")], &[]);
    }
    if inc(MENU_SETS) {
        b += &anchor("valCustomMenuSetsSectionAnchor_");
        let _ = writeln!(
            b,
            "<h2>{}</h2>",
            fe("Jeux de menus personnalisés", "Custom Menu Sets")
        );
        let rows: Vec<Vec<String>> = m
            .sets
            .values()
            .map(|s| {
                let menus: Vec<String> = s
                    .menus
                    .iter()
                    .filter_map(|id| m.menus.get(id))
                    .map(|x| format!("<a href=\"#{}CustomMenuAnchor_\">{}</a>", x.id, h(&x.name)))
                    .collect();
                vec![h(&s.name), menus.join("<br>")]
            })
            .collect();
        table(&mut b, &[fe("Nom", "Name"), fe("Menus", "Menus")], &rows);
    }
    if inc(MENUS) {
        b += &anchor("valCustomMenusSectionAnchor_");
        let _ = writeln!(b, "<h2>{}</h2>", fe("Menus personnalisés", "Custom Menus"));
        let rows: Vec<Vec<String>> = m
            .menus
            .values()
            .map(|x| {
                vec![
                    format!(
                        "{}{}",
                        anchor(&format!("{}CustomMenuAnchor_", x.id)),
                        h(&x.name)
                    ),
                    x.items.len().to_string(),
                    h(&x.comment),
                ]
            })
            .collect();
        table(
            &mut b,
            &[
                fe("Nom", "Name"),
                fe("Éléments", "Items"),
                fe("Commentaire", "Comment"),
            ],
            &rows,
        );
    }
    b += &anchor("valThemesSectionAnchor_");
    let _ = writeln!(b, "<h2>{}</h2>", fe("Thèmes", "Themes"));
    let rows: Vec<Vec<String>> = db.themes.iter().map(|x| vec![h(&x.name)]).collect();
    table(&mut b, &[fe("Nom", "Name")], &rows);
    b
}

/// « Normal, Texte », « Calculé, Nombre » (§2.1.2).
fn field_type(f: &engine::Field, fr: bool) -> String {
    use fmp12::schema::DataType as D;
    let kind = match (f.kind, fr) {
        (FieldKind::Calculated, true) => "Calculé",
        (FieldKind::Calculated, false) => "Calculation",
        (FieldKind::Summary, true) => "Statistique",
        (FieldKind::Summary, false) => "Summary",
        (_, true) => "Normal",
        (_, false) => "Normal",
    };
    let ty = match (f.data_type, fr) {
        (D::Text, true) => "Texte",
        (D::Number, true) => "Nombre",
        (D::Date, true) => "Date",
        (D::Time, true) => "Heure",
        (D::Timestamp, true) => "Horodatage",
        (D::Container, true) => "Multimédia",
        (D::Text, false) => "Text",
        (D::Number, false) => "Number",
        (D::Date, false) => "Date",
        (D::Time, false) => "Time",
        (D::Timestamp, false) => "Timestamp",
        (D::Container, false) => "Container",
        (D::Unknown(_), _) => "?",
    };
    format!("{kind}, {ty}")
}

/// The options cell, in §2.1.2's order. ponytail: the index language is
/// left out (its names are not in the spec).
fn field_options(m: &Model<'_>, f: &engine::Field, fr: bool) -> Vec<String> {
    let fe = |a: &'static str, b: &'static str| if fr { a } else { b };
    // « TO ::field » in the HTML report's calculations.
    let calc = |s: &str| m.calc(s, fr).replace("::", " ::");
    let mut v = Vec::new();
    if let Some(c) = &f.calc {
        v.push(format!("{} {}", fe("Calcul :", "Calculation:"), calc(c)));
    }
    if let Some(c) = &f.auto_calc {
        v.push(format!(
            "{} {}",
            fe("Entrée automatique :", "Auto-enter:"),
            calc(c)
        ));
    } else if f.def.auto_serial() {
        v.push(format!(
            "{} {}",
            fe("Entrée automatique :", "Auto-enter:"),
            fe("Numéro de série", "Serial number")
        ));
    }
    if let Some(c) = &f.validation_calc {
        v.push(format!("{} {}", fe("Contrôle :", "Validation:"), calc(c)));
    }
    let reps = f.def.max_repetitions();
    if reps > 1 {
        v.push(format!(
            "{} {reps}",
            fe(
                "Autres options : Rubrique multivaluée :",
                "Other options: Repeating field:"
            )
        ));
    }
    if f.kind == FieldKind::Normal {
        use fmp12::schema::Indexing;
        let ix = match (f.def.indexing(), fr) {
            (Indexing::All, true) => "Toutes",
            (Indexing::Minimal, true) => "Minimale",
            (Indexing::None, true) => "Aucune",
            (Indexing::All, false) => "All",
            (Indexing::Minimal, false) => "Minimal",
            (Indexing::None, false) => "None",
        };
        v.push(format!("{} {ix}", fe("Indexation :", "Indexing:")));
    }
    v
}

// ------------------------------------------------------------------- XML

/// Text as UTF-16 little-endian with a byte order mark (§2.1.3).
pub fn utf16(s: &str) -> Vec<u8> {
    let mut v = vec![0xFF, 0xFE];
    for u in s.encode_utf16() {
        v.extend(u.to_le_bytes());
    }
    v
}

/// An XML document, one element per line, indented with tabs.
struct X {
    s: String,
    d: usize,
}

impl X {
    fn attrs(at: &[(&str, String)]) -> String {
        at.iter()
            .map(|(k, v)| format!(" {k}=\"{}\"", a(v)))
            .collect()
    }
    fn line(&mut self, s: &str) {
        self.s.push_str(&"\t".repeat(self.d));
        self.s.push_str(s);
        self.s.push('\n');
    }
    fn open(&mut self, tag: &str, at: &[(&str, String)]) {
        self.line(&format!("<{tag}{}>", Self::attrs(at)));
        self.d += 1;
    }
    fn close(&mut self, tag: &str) {
        self.d -= 1;
        self.line(&format!("</{tag}>"));
    }
    fn empty(&mut self, tag: &str, at: &[(&str, String)]) {
        self.line(&format!("<{tag}{}/>", Self::attrs(at)));
    }
    fn text(&mut self, tag: &str, at: &[(&str, String)], text: &str) {
        self.line(&format!("<{tag}{}>{}</{tag}>", Self::attrs(at), h(text)));
    }
    /// A calculation and its `DisplayCalculation` chunks.
    fn calc(&mut self, text: &str) {
        self.line(&format!(
            "<Calculation><![CDATA[{}]]></Calculation>",
            text.replace("]]>", "]]]]><![CDATA[>")
        ));
        self.open("DisplayCalculation", &[]);
        for (func, s) in chunks(text) {
            let ty = if func { "FunctionRef" } else { "NoRef" };
            self.text("Chunk", &[("type", ty.into())], &s);
        }
        self.close("DisplayCalculation");
    }
}

/// A calculation's text as chunks: function names (a name followed by
/// `(`) and the rest (🔸 the chunk types of field references: written as
/// plain text).
pub fn chunks(s: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut push = |func: bool, t: &str| match out.last_mut() {
        Some((false, last)) if !func => last.push_str(t),
        _ => out.push((func, t.to_string())),
    };
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap_or(' ');
        if word(c) {
            let n = rest.find(|c: char| !word(c)).unwrap_or(rest.len());
            let after = rest[n..].trim_start();
            let prev = s[..i].chars().next_back();
            let func = after.starts_with('(') && prev != Some(':') && !c.is_ascii_digit();
            push(func, &rest[..n]);
            i += n;
        } else {
            push(false, &rest[..c.len_utf8()]);
            i += c.len_utf8();
        }
    }
    out
}

fn tf(b: bool) -> String {
    if b { "True" } else { "False" }.into()
}

/// The XML report saved as `<stem>.xml` (§2.1.3, D02b): the summary and
/// one detail file per file, side by side.
pub fn xml(stem: &str, models: &[Model<'_>], o: &Options) -> Vec<(String, Vec<u8>)> {
    let version = env!("CARGO_PKG_VERSION");
    let mut x = X {
        s: "<?xml version=\"1.0\"?>\n".into(),
        d: 0,
    };
    x.open(
        "FMPReport",
        &[
            ("creationTime", o.time.clone()),
            ("creationDate", o.date.clone()),
            ("type", "Summary".into()),
            ("version", version.into()),
        ],
    );
    for m in models {
        x.open(
            "File",
            &[
                ("link", format!(".//{}_fmp12.xml", m.name)),
                ("name", format!("{}.fmp12", m.name)),
                ("path", m.folder.clone()),
            ],
        );
        let c = m.counts();
        let n = |i: usize| vec![("count", c[i].0.to_string())];
        x.empty("BaseTables", &n(0));
        x.empty("Tables", &[("count", m.db.occurrences.len().to_string())]);
        x.empty("Relationships", &n(1));
        x.empty("Accounts", &n(5));
        x.empty("Privileges", &n(6));
        x.empty("ExtendedPrivileges", &n(7));
        x.empty("FileAccess", &[("count", "0".into())]);
        x.empty("Layouts", &n(2));
        x.empty("Scripts", &n(4));
        x.empty("ValueLists", &n(3));
        x.empty("CustomFunctions", &n(8));
        x.empty("FileReferences", &n(9));
        x.empty("CustomMenuSets", &n(10));
        x.empty("CustomMenus", &n(11));
        x.close("File");
    }
    x.close("FMPReport");
    let mut out = vec![(format!("{stem}.xml"), utf16(&x.s))];
    for m in models {
        out.push((
            format!("{}_fmp12.xml", m.name),
            utf16(&report_xml(stem, m, o, version)),
        ));
    }
    out
}

fn data_type(t: fmp12::schema::DataType) -> &'static str {
    use fmp12::schema::DataType as D;
    match t {
        D::Text => "Text",
        D::Number => "Number",
        D::Date => "Date",
        D::Time => "Time",
        D::Timestamp => "TimeStamp",
        D::Container => "Binary",
        D::Unknown(_) => "Unknown",
    }
}

/// One file's detail report: its catalogues in §2.1.3's order.
fn report_xml(stem: &str, m: &Model<'_>, o: &Options, version: &str) -> String {
    let fr = o.fr;
    let db = m.db;
    let inc = |i: usize| o.include[i];
    let mut x = X {
        s: "<?xml version=\"1.0\"?>\n".into(),
        d: 0,
    };
    x.open(
        "FMPReport",
        &[
            ("link", format!("{stem}.xml")),
            ("creationTime", o.time.clone()),
            ("creationDate", o.date.clone()),
            ("type", "Report".into()),
            ("version", version.into()),
        ],
    );
    x.open(
        "File",
        &[
            ("name", format!("{}.fmp12", m.name)),
            ("path", m.folder.clone()),
        ],
    );
    let file = fmp12::File::from_bytes(m.bytes.clone()).ok().map(|mut f| {
        f.set_external_tables(m.db.external_schema());
        f
    });
    let names = file
        .as_ref()
        .and_then(|f| fmp12::calc::FileNames::load(f).ok());
    // BaseTableCatalog.
    x.open("BaseTableCatalog", &[]);
    for t in &db.tables {
        x.open(
            "BaseTable",
            &[
                ("id", t.id.to_string()),
                ("records", t.records.len().to_string()),
                ("comment", String::new()),
                ("name", t.name.clone()),
            ],
        );
        x.open("FieldCatalog", &[]);
        for f in &t.fields {
            let kind = match f.kind {
                FieldKind::Calculated => "Calculated",
                FieldKind::Summary => "Summary",
                _ => "Normal",
            };
            x.open(
                "Field",
                &[
                    ("id", f.id.to_string()),
                    ("dataType", data_type(f.data_type).into()),
                    ("fieldType", kind.into()),
                    ("name", f.name.clone()),
                ],
            );
            x.text("Comment", &[], &f.def.comment);
            x.open("AutoEnter", &[]);
            if let Some(c) = &f.auto_calc {
                x.calc(&m.calc(c, fr));
            }
            x.close("AutoEnter");
            x.open("Validation", &[]);
            if let Some(c) = &f.validation_calc {
                x.calc(&m.calc(c, fr));
            }
            x.close("Validation");
            x.empty(
                "Storage",
                &[("maxRepetition", f.def.max_repetitions().to_string())],
            );
            x.empty("Annotation", &[]);
            x.empty("DisplayNames", &[]);
            if let Some(c) = &f.calc {
                x.calc(&m.calc(c, fr));
            }
            x.close("Field");
        }
        x.close("FieldCatalog");
        x.close("BaseTable");
    }
    x.close("BaseTableCatalog");
    x.open("BaseDirectoryCatalog", &[]);
    x.open("Options", &[]);
    x.empty("Thumbnails", &[]);
    x.close("Options");
    x.open("BaseDirectoryList", &[]);
    x.empty("BaseDirectory", &[("path", db.base_folder.clone())]);
    x.close("BaseDirectoryList");
    x.close("BaseDirectoryCatalog");
    // RelationshipGraph.
    x.open("RelationshipGraph", &[]);
    x.open("TableList", &[]);
    for t in &db.occurrences {
        let base = db.table(t.base_table).map_or("", |b| b.name.as_str());
        x.empty(
            "Table",
            &[
                ("id", (0x104000 | u64::from(t.id)).to_string()),
                (
                    "baseTableId",
                    fmp12::graph::native_id(t.base_table).to_string(),
                ),
                ("baseTable", base.into()),
                ("name", t.name.clone()),
            ],
        );
    }
    x.close("TableList");
    x.open("RelationshipList", &[]);
    if inc(RELATIONSHIPS) {
        for r in &db.relationships {
            x.open("Relationship", &[("id", r.id.to_string())]);
            for (tag, to, create, delete, sort) in [
                (
                    "LeftTable",
                    r.left,
                    r.left_cascade_create(),
                    r.left_cascade_delete(),
                    &r.left_sort,
                ),
                (
                    "RightTable",
                    r.right,
                    r.right_cascade_create(),
                    r.right_cascade_delete(),
                    &r.right_sort,
                ),
            ] {
                x.open(
                    tag,
                    &[
                        ("cascadeCreate", tf(create)),
                        ("cascadeDelete", tf(delete)),
                        ("name", m.occ_name(to)),
                    ],
                );
                x.open("SortList", &[]);
                for k in sort {
                    x.empty(
                        "Field",
                        &[
                            ("table", m.occ_name(k.to)),
                            ("id", k.field.to_string()),
                            ("name", m.field_name(k.to, k.field)),
                        ],
                    );
                }
                x.close("SortList");
                x.close(tag);
            }
            x.open("JoinPredicateList", &[]);
            for p in &r.predicates {
                // 🔸 only « Equal » was read; the others by their name.
                let ty = match p.op {
                    fmp12::graph::JoinOp::Equal => "Equal".to_string(),
                    o => format!("{o:?}"),
                };
                x.open("JoinPredicate", &[("type", ty)]);
                for (tag, to, f) in [
                    ("LeftField", r.left, p.left_field),
                    ("RightField", r.right, p.right_field),
                ] {
                    x.open(tag, &[]);
                    x.empty(
                        "Field",
                        &[
                            ("table", m.occ_name(to)),
                            ("id", f.to_string()),
                            ("name", m.field_name(to, f)),
                        ],
                    );
                    x.close(tag);
                }
                x.close("JoinPredicate");
            }
            x.close("JoinPredicateList");
            x.close("Relationship");
        }
    }
    x.close("RelationshipList");
    x.close("RelationshipGraph");
    // LayoutCatalog: the objects as on the clipboard, not indented.
    x.open("LayoutCatalog", &[]);
    let text = |src: &[u8]| match &names {
        Some(n) => m.calc(&script::xmlcopy::calc_text(src, n), fr),
        None => String::new(),
    };
    let copts = fmstore::xmlcopy::Options {
        calc_text: Some(&text),
        ..Default::default()
    };
    for l in m.layouts() {
        let to = (l.table_occurrence & 0xFFF) as u32;
        x.open(
            "Layout",
            &[
                ("width", l.width.to_string()),
                ("id", l.id.to_string()),
                ("name", l.name.clone()),
            ],
        );
        x.empty(
            "Table",
            &[
                ("id", l.table_occurrence.to_string()),
                ("name", m.occ_name(to)),
            ],
        );
        let ids: Vec<u32> = l.objects.iter().map(|o| o.id as u32).collect();
        if let Ok(objs) = fmstore::xmlcopy::layout_objects(&m.bytes, l.id, &ids, &copts, 0) {
            for line in objs.lines().map(str::trim_start).filter(|s| !s.is_empty()) {
                x.s.push_str(line);
                x.s.push('\n');
            }
        }
        x.close("Layout");
    }
    x.close("LayoutCatalog");
    // ValueListCatalog.
    x.open("ValueListCatalog", &[]);
    if inc(VALUE_LISTS) {
        for v in &db.value_lists {
            x.open(
                "ValueList",
                &[("id", v.id.to_string()), ("name", v.name.clone())],
            );
            match &v.source {
                fmp12::valuelists::Source::Custom(s) => {
                    x.empty("Source", &[("value", "Custom".into())]);
                    x.open("CustomValues", &[]);
                    for t in s.split(['\r', '\n']).filter(|t| !t.is_empty()) {
                        x.text("Text", &[], t);
                    }
                    x.close("CustomValues");
                }
                fmp12::valuelists::Source::Field { to, field, .. } => {
                    x.open("Source", &[("value", "Field".into())]);
                    x.empty(
                        "PrimaryField",
                        &[
                            ("table", m.occ_name(*to)),
                            ("id", field.to_string()),
                            ("name", m.field_name(*to, *field)),
                        ],
                    );
                    x.close("Source");
                }
                _ => x.empty("Source", &[]),
            }
            x.close("ValueList");
        }
    }
    x.close("ValueListCatalog");
    // ScriptCatalog: each step as on the clipboard, with its StepText.
    x.open("ScriptCatalog", &[]);
    let sn = m.names();
    for s in m.scripts() {
        x.open(
            "Script",
            &[
                ("includeInMenu", tf(s.in_menu())),
                ("SiriShortcutVisible", tf(false)),
                ("runFullAccess", tf(false)),
                ("id", s.id.to_string()),
                ("name", s.name.clone()),
            ],
        );
        x.open("StepList", &[]);
        let all: Vec<usize> = (0..s.steps.len()).collect();
        let clip = fmstore::clipboard::copy(
            &m.bytes,
            fmstore::clipboard::Selection::Steps {
                script: s.id,
                positions: &all,
            },
            Some(&text),
        )
        .ok()
        .flatten()
        .map(|(_, c)| step_bodies(&c))
        .unwrap_or_default();
        for (i, st) in s.steps.iter().enumerate() {
            let name = if fr {
                script::text::step_name_fr(st.id)
            } else {
                fmstore::xmlcopy::step_name(st.id)
            }
            .map_or_else(|| st.id.to_string(), str::to_string);
            x.open(
                "Step",
                &[
                    ("enable", tf(st.enabled)),
                    ("id", st.id.to_string()),
                    ("name", name),
                ],
            );
            x.text("StepText", &[], &script::text::step_text_in(st, &sn, fr));
            if let Some(body) = clip.get(i).filter(|b| !b.is_empty()) {
                x.line(body);
            }
            x.close("Step");
        }
        x.close("StepList");
        x.close("Script");
    }
    x.close("ScriptCatalog");
    // Security.
    let set_name = |id: u32| {
        db.privilege_sets
            .iter()
            .find(|p| p.id == id)
            .map_or(String::new(), |p| p.name.clone())
    };
    x.open("AccountCatalog", &[]);
    if inc(ACCOUNTS) {
        for ac in &db.accounts {
            x.open(
                "Account",
                &[
                    ("id", ac.id.to_string()),
                    ("privilegeSet", set_name(ac.privilege_set)),
                    ("changePasswordOnNextLogin", tf(ac.must_change)),
                    ("managedBy", "FileMaker".into()),
                    (
                        "status",
                        if ac.active { "Active" } else { "Inactive" }.into(),
                    ),
                    ("name", ac.name.clone()),
                ],
            );
            x.text("Description", &[], &ac.description);
            x.close("Account");
        }
    }
    x.close("AccountCatalog");
    x.open("PrivilegesCatalog", &[]);
    for p in &db.privilege_sets {
        x.empty(
            "PrivilegeSet",
            &[
                ("id", p.id.to_string()),
                ("comment", p.description.clone()),
                ("name", p.name.clone()),
            ],
        );
    }
    x.close("PrivilegesCatalog");
    x.open("ExtendedPrivilegeCatalog", &[]);
    for e in &m.extended {
        x.empty(
            "ExtendedPrivilege",
            &[
                ("id", e.id.to_string()),
                ("comment", e.description.clone()),
                ("name", e.keyword.clone()),
            ],
        );
    }
    x.close("ExtendedPrivilegeCatalog");
    if inc(FILE_ACCESS) {
        x.open("AuthFileCatalog", &[("requireAuthorization", tf(false))]);
        x.empty("Inbound", &[]);
        x.empty("Outbound", &[]);
        x.close("AuthFileCatalog");
    }
    x.open("CustomFunctionCatalog", &[]);
    if inc(FUNCTIONS) {
        for f in db
            .custom_functions
            .list
            .iter()
            .filter(|f| f.kind == fmp12::custom_functions::Kind::Function)
        {
            x.open(
                "CustomFunction",
                &[("id", f.id.to_string()), ("name", f.name.clone())],
            );
            if let Some(c) = db.custom_functions.formulas.get(&f.id) {
                x.calc(&m.calc(c, fr));
            }
            x.close("CustomFunction");
        }
    }
    x.close("CustomFunctionCatalog");
    x.empty("ExternalDataSourcesCatalog", &[]);
    x.open("CustomMenuSetCatalog", &[]);
    if inc(MENU_SETS) {
        for s in m.sets.values() {
            x.empty(
                "CustomMenuSet",
                &[("id", s.id.to_string()), ("name", s.name.clone())],
            );
        }
    }
    x.close("CustomMenuSetCatalog");
    x.open("CustomMenuCatalog", &[]);
    if inc(MENUS) {
        for mn in m.menus.values() {
            x.open(
                "CustomMenu",
                &[("id", mn.id.to_string()), ("name", mn.name.clone())],
            );
            x.empty("MenuItemList", &[("count", mn.items.len().to_string())]);
            x.close("CustomMenu");
        }
    }
    x.close("CustomMenuCatalog");
    x.open("Options", &[]);
    let enc = if db.encrypted_at_rest {
        "AES_256"
    } else {
        "None"
    };
    x.empty("Encryption", &[("type", enc.into())]);
    x.open("OnOpen", &[]);
    x.text("MinimumAllowedVersion", &[], "12.0");
    x.close("OnOpen");
    x.text(
        "DefaultCustomMenuSet",
        &[],
        l("[Menus standard]", "[Standard Menus]"),
    );
    x.text(
        "DefaultTheme",
        &[],
        db.themes.first().map_or("", |t| t.name.as_str()),
    );
    x.close("Options");
    x.open("ThemeCatalog", &[]);
    for t in &db.themes {
        x.open("Theme", &[("name", t.name.clone())]);
        x.empty("CustomStyles", &[]);
        x.empty("DefaultStyles", &[]);
        x.close("Theme");
    }
    x.close("ThemeCatalog");
    x.close("File");
    x.close("FMPReport");
    x.s
}

/// The children of each `Step` of a clipboard snippet, in order
/// (`""` for an empty step).
fn step_bodies(snippet: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = snippet;
    while let Some(i) = rest.find("<Step ") {
        rest = &rest[i..];
        let Some(gt) = rest.find('>') else { break };
        if rest[..gt].ends_with('/') {
            out.push(String::new());
            rest = &rest[gt + 1..];
            continue;
        }
        let Some(end) = rest.find("</Step>") else {
            break;
        };
        out.push(rest[gt + 1..end].to_string());
        rest = &rest[end + 7..];
    }
    out
}

/// Writes the report files into `dir`.
pub fn write(dir: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    for (rel, bytes) in files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, bytes)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the App

impl App {
    /// The files the report can include: this window's and the other open
    /// files, opened with full access (§2.1.1).
    fn ddr_files(&self) -> Vec<&App> {
        std::iter::once(self)
            .chain(self.others.iter())
            .filter(|a| a.doc.as_ref().is_some_and(|d| d.db.full_access()))
            .collect()
    }

    /// Tools › Database Design Report… (§2.1.1).
    pub(crate) fn open_ddr(&mut self) {
        let files = self
            .ddr_files()
            .iter()
            .filter_map(|a| a.doc.as_ref())
            .map(|d| (format!("{}.fmp12", d.name), true))
            .collect();
        self.app15.ddr = Some(Dialog {
            files,
            include: [true; 7],
            xml: false,
            auto_open: true,
        });
    }

    /// The report's files for the checked files of `dlg`.
    pub(crate) fn ddr_report(
        &self,
        stem: &str,
        dlg: &Dialog,
        date: &str,
        time: &str,
    ) -> Vec<(String, Vec<u8>)> {
        let apps = self.ddr_files();
        let scripts: Vec<Vec<Script>> = apps
            .iter()
            .map(|a| match (&a.engine, a.workspace.dirty) {
                (_, true) => a.workspace.scripts.clone(),
                (Some(e), false) => e.scripts.clone(),
                (None, false) => Vec::new(),
            })
            .collect();
        let models: Vec<Model<'_>> = apps
            .iter()
            .zip(&scripts)
            .zip(&dlg.files)
            .filter(|(_, (_, on))| *on)
            .filter_map(|((a, s), _)| {
                let d = a.doc.as_ref()?;
                let bytes =
                    crate::saved_bytes(d, Some(s)).unwrap_or_else(|_| d.file.bytes().to_vec());
                let folder = d
                    .path
                    .as_ref()
                    .and_then(|p| std::path::absolute(p).ok()?.parent().map(Path::to_path_buf))
                    .map(|p| {
                        let mut s = p.to_string_lossy().into_owned();
                        s.push(std::path::MAIN_SEPARATOR);
                        s
                    })
                    .unwrap_or_default();
                Some(Model {
                    name: d.name.clone(),
                    folder,
                    db: &d.db,
                    layouts: &d.layouts,
                    scripts: s,
                    extended: fmp12::security::Security::load(&d.file)
                        .map(|x| x.extended)
                        .unwrap_or_default(),
                    menus: fmstore::menus::read_menus(&bytes).unwrap_or_default(),
                    sets: fmstore::menus::read_menu_sets(&bytes).unwrap_or_default(),
                    sources: fmstore::occurrences::read_source_catalog(&bytes)
                        .map_or(0, |c| c.entries.len()),
                    bytes,
                })
            })
            .collect();
        let o = Options {
            include: dlg.include,
            fr: i18n::french(),
            date: date.into(),
            time: time.into(),
        };
        if dlg.xml {
            xml(stem, &models, &o)
        } else {
            html(stem, &models, &o)
        }
    }

    /// The local date and time (the file's formats).
    fn ddr_now(&self) -> (String, String) {
        let (Some(d), Some(t)) = (self.doc.as_ref(), self.table()) else {
            return Default::default();
        };
        let get = |s: &str| engine::stored_text(&d.db.eval_source(s, t, 0, None), &d.db.locale);
        (get("Get ( CurrentDate )"), get("Get ( CurrentTime )"))
    }

    /// The dialog (§2.1.1); *Créer* asks where with « Enregistrer le
    /// rapport », writes the report and opens it when asked to.
    pub(crate) fn ddr_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.app15.ddr.take() else {
            return;
        };
        let mut done = None;
        let title = l(
            "Rapport sur la structure des bases de données",
            "Database Design Report",
        );
        // VIS-91: capture pixels from `wpf::origin`.
        let shut = wpf::dialog(ctx, "app15_ddr", title, [585.0, 500.0], |ui| {
            let o = wpf::origin(ui);
            let intro = l(
                "Créez un rapport XML ou HTML (compatible Web) sur la structure de vos bases de données. Seuls les fichiers ouverts avec toutes les autorisations peuvent être inclus. Un fichier est identifié par \"*\" lorsqu'un sous-ensemble de ses tables est sélectionné.",
                "Create an XML or HTML (web compatible) report on the structure of your databases. Only files opened with full access can be included. A file is marked with \"*\" when a subset of its tables is selected.",
            );
            let shown = l(
                "Créez un rapport XML ou HTML (compatible Web) sur la structure de vos bases de données. Seuls les
fichiers ouverts avec toutes les autorisations peuvent être inclus. Un fichier est identifié par \"*\" lorsqu'un
sous-ensemble de ses tables est sélectionné.",
                "Create an XML or HTML (web compatible) report on the structure of your databases. Only files opened with full access can be included. A file is marked with \"*\" when a subset of its tables is selected.",
            );
            wpf::para_lines(ui, at(o, [11.0, 42.0, 546.0, 45.0]), intro, shown);
            for y in [238.0, 391.0, 456.0] {
                wpf::separator(ui, at(o, [11.0, y, 564.0, 1.0]));
            }
            let checked = |on: bool, s: &str| match (i18n::french(), on) {
                (true, true) => format!("Vérifié {s}"),
                (true, false) => format!("Non vérifié {s}"),
                (false, true) => format!("Checked {s}"),
                (false, false) => format!("Unchecked {s}"),
            };
            let files = l("Fichiers disponibles :", "Available Files:");
            let fields = l(
                "Incl. rubriques de tab. ds fichier sélec.:",
                "Include fields from tables in selected file:",
            );
            let include = l("Inclure au rapport :", "Include in Report:");
            for (x, y, w, h, s) in [
                (11.0, 109.0, 276.0, 117.0, files),
                (301.0, 109.0, 274.0, 117.0, fields),
                (11.0, 263.0, 564.0, 117.0, include),
            ] {
                wpf::ink(ui, o, x, y - 17.0, s, wpf::INK);
                let r = at(o, [x, y, w, h]);
                let line = if y < 200.0 && x < 100.0 {
                    0xB7D9ED
                } else {
                    0x828790
                };
                wpf::list_box(ui, r, crate::chrome::rgb(line));
                crate::chrome::region(ui, r, s);
            }
            // 🔸 whether the fields list fills when a file line is selected.
            for (i, (name, on)) in dlg.files.iter_mut().enumerate() {
                let y = 111.0 + 22.0 * i as f32;
                if y > 200.0 {
                    break;
                }
                wpf::named_row(ui, at(o, [13.0, y, 272.0, 21.0]), &checked(*on, name));
                wpf::check_bare(ui, at(o, [17.0, y + 4.0, 16.0, 15.0]), name, on, true);
                wpf::text(ui, o, 63.0, y + 3.0, name, wpf::INK);
            }
            let inner = at(o, [13.0, 265.0, 560.0, 113.0]);
            let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            rows.set_clip_rect(inner.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .id_salt("ddr_include")
                .auto_shrink(false)
                .show(&mut rows, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    for (i, (fr, en)) in INCLUDE.iter().enumerate() {
                        let size = egui::vec2(543.0, 22.0);
                        let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        let s = l(fr, en);
                        let on = &mut dlg.include[i];
                        wpf::named_row(ui, rr.with_max_y(rr.bottom() - 1.0), &checked(*on, s));
                        let ro = rr.min - egui::vec2(13.0, 265.0);
                        wpf::check_bare(ui, at(ro, [17.0, 269.0, 16.0, 15.0]), s, on, true);
                        wpf::text(ui, ro, 35.0, 268.0, s, wpf::ROW_INK);
                    }
                });
            for (y, w, s) in [
                (401.0, 103.0, l("Format du rapport :", "Report Format:")),
                (461.0, 108.0, l("Gestion des fichiers :", "File Handling:")),
            ] {
                crate::chrome::region(ui, at(o, [13.0, y, 120.0, 16.0]), s);
                wpf::text_in(ui, at(o, [13.0, y, w, 15.0]), s, s, wpf::INK);
            }
            if wpf::radio_in(
                ui,
                at(o, [158.0, 401.0, 90.0, 16.0]),
                "HTML",
                !dlg.xml,
                true,
            ) {
                dlg.xml = false;
            }
            if wpf::radio_in(ui, at(o, [158.0, 424.0, 90.0, 16.0]), "XML", dlg.xml, true) {
                dlg.xml = true;
            }
            let auto = l(
                "Ouverture automatique du rapport après sa création",
                "Automatically open report when done",
            );
            let r = at(o, [158.0, 461.0, 310.0, 16.0]);
            wpf::check_in(ui, r, auto, true, &mut dlg.auto_open, true);
            let any = dlg.files.iter().any(|f| f.1);
            let b = |x: f32, s: &str, on: bool, default: bool| {
                wpf::button(ui, at(o, [x, 489.0, 75.0, 22.0]), s, on, default).clicked()
            };
            if b(419.0, l("Créer", "Create"), any, true) {
                done = Some(true);
            }
            if b(500.0, l("Annuler", "Cancel"), true, false) {
                done = Some(false);
            }
        });
        if shut {
            done = Some(false);
        }
        match done {
            Some(true) => self.create_ddr(&dlg),
            Some(false) => {}
            None => self.app15.ddr = Some(dlg),
        }
    }

    /// *Créer*: « Enregistrer le rapport », `Sommaire.html` or
    /// `Sommaire.xml` (§2.1.1).
    #[cfg(not(target_arch = "wasm32"))]
    fn create_ddr(&mut self, dlg: &Dialog) {
        let (ext, ty) = if dlg.xml {
            ("xml", "XML (*.xml)")
        } else {
            ("html", "HTML (*.html)")
        };
        let Some(p) = crate::launch::save_file(
            rfd::FileDialog::new()
                .set_title(l("Enregistrer le rapport", "Save Report"))
                .add_filter(ty, &[ext])
                .set_file_name(format!("{}.{ext}", l("Sommaire", "Summary"))),
        ) else {
            return;
        };
        let stem = p
            .file_stem()
            .map_or("Sommaire".into(), |s| s.to_string_lossy().into_owned());
        let dir: PathBuf = p.parent().map(Path::to_path_buf).unwrap_or_default();
        let (date, time) = self.ddr_now();
        let files = self.ddr_report(&stem, dlg, &date, &time);
        if let Err(e) = write(&dir, &files) {
            self.error = Some(e.to_string());
            return;
        }
        if dlg.auto_open {
            let path = dir.join(format!("{stem}.{ext}"));
            let url = format!(
                "file:///{}",
                path.to_string_lossy()
                    .replace('\\', "/")
                    .trim_start_matches('/')
            );
            crate::script_ui::open_url(&url);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn create_ddr(&mut self, _dlg: &Dialog) {}
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn report(xml: bool, include: [bool; 7]) -> Vec<(String, Vec<u8>)> {
        let app = crate::ui_tests::shop_app();
        let name = app.doc.as_ref().unwrap().name.clone();
        let dlg = Dialog {
            files: vec![(format!("{name}.fmp12"), true)],
            include,
            xml,
            auto_open: false,
        };
        app.ddr_report("R5_HTML", &dlg, "14/12/2026", "18:21:23")
    }

    fn text(files: &[(String, Vec<u8>)], rel: &str) -> String {
        let b = &files.iter().find(|f| f.0 == rel).expect(rel).1;
        if b.starts_with(&[0xFF, 0xFE]) {
            let u: Vec<u16> = b[2..]
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u).unwrap()
        } else {
            String::from_utf8(b.clone()).unwrap()
        }
    }

    /// D02: the HTML report's files; D03: the overview row's links; the
    /// frameset, navigation and detail anchors (§2.1.2).
    #[test]
    fn html_report() {
        let files = report(false, [true; 7]);
        let app = crate::ui_tests::shop_app();
        let f = app.doc.as_ref().unwrap().name.clone();
        let names: Vec<&str> = files.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            names,
            [
                "R5_HTML.html".to_string(),
                "Styles.css".into(),
                format!("{f}_ddr/index.html"),
                format!("{f}_ddr/{f}_n.html"),
                format!("{f}_ddr/{f}.html"),
                format!("{f}_ddr/Styles.css"),
            ]
        );
        let overview = text(&files, "R5_HTML.html");
        assert!(
            overview
                .starts_with("<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\"")
        );
        assert!(overview.contains("charset=UTF-8"));
        assert!(overview.contains("14/12/2026"));
        assert!(overview.contains(&format!("<a href=\"./{f}_ddr/index.html\">{f}.fmp12</a>")));
        for anchor in [
            "valTablesSectionAnchor_",
            "valRelationshipsSectionAnchor_",
            "valLayoutsSectionAnchor_",
            "valValueListsSectionAnchor_",
            "valScriptsSectionAnchor_",
            "valAccountsSectionAnchor_",
        ] {
            assert!(
                overview.contains(&format!("./{f}_ddr/index.html?{anchor}")),
                "{anchor}"
            );
        }
        assert!(!overview.contains("FileMaker"), "BaseCraft's name only");
        let frames = text(&files, &format!("{f}_ddr/index.html"));
        assert!(frames.contains("cols=\"150,*\"") && frames.contains(&format!("{f}_n.html")));
        let nav = text(&files, &format!("{f}_ddr/{f}_n.html"));
        assert!(nav.contains("href=\"../R5_HTML.html\" target=\"_top\""));
        for (a, ..) in NAV.iter().filter(|n| !n.0.is_empty()) {
            assert!(nav.contains(&format!("#{a}\"")), "{a}");
        }
        let d = text(&files, &format!("{f}_ddr/{f}.html"));
        assert!(d.contains("<title></title>"));
        for (a, ..) in NAV.iter().filter(|n| !n.0.is_empty()) {
            assert!(d.contains(&format!("<a name=\"{a}\">")), "{a}");
        }
        assert!(d.contains("valThemesSectionAnchor_"));
        assert!(d.contains("valFileAccessInboundSectionAnchor_"));
        let db = &app.doc.as_ref().unwrap().db;
        let t = &db.tables[0];
        assert!(d.contains(&format!("{}TableAnchor_", t.id)));
        assert!(d.contains(&format!("{}FieldAnchor_", t.fields[0].id)));
        assert!(
            d.contains(&format!(
                "Nom de table : {} - {} Rubriques",
                t.name,
                t.fields.len()
            )) || !i18n::french()
        );
        let ls = &app.doc.as_ref().unwrap().layouts;
        let l = ls
            .iter()
            .find(|l| {
                l.objects
                    .iter()
                    .any(|o| o.kind == fmp12::layouts::kind::FIELD)
            })
            .unwrap();
        assert!(d.contains(&format!("{}LayoutAnchor_toc", l.id)));
        let fo = l
            .objects
            .iter()
            .find(|o| o.kind == fmp12::layouts::kind::FIELD)
            .unwrap();
        assert!(d.contains(&object_anchor("Field", &fo.bounds)));
        let r = &db.relationships[0];
        assert!(d.contains(&format!("{}RelationshipAnchor_", rel_name_for(db, r))));
        // Unchecking Liens leaves its section and navigation entries out.
        let mut inc = [true; 7];
        inc[RELATIONSHIPS] = false;
        let files = report(false, inc);
        let d = text(&files, &format!("{f}_ddr/{f}.html"));
        assert!(!d.contains("valDetailsSectionAnchor_"));
    }

    fn rel_name_for(db: &Database, r: &fmp12::graph::Relationship) -> String {
        let n = |to: u32| {
            db.occurrences
                .iter()
                .find(|o| o.id == to)
                .unwrap()
                .name
                .clone()
        };
        format!("{}={}", n(r.left), n(r.right))
    }

    /// §2.1.2: the object anchor's form.
    #[test]
    fn object_anchor_form() {
        let b = fmp12::layouts::Bounds {
            top: 186.0,
            left: 138.0,
            bottom: 218.0,
            right: 259.0,
        };
        assert_eq!(
            object_anchor("Field", &b),
            "Field186.0000000138.0000000218.0000000259.0000000LayoutObjectAnchor_"
        );
    }

    /// D02b: the XML report: the summary and `<file>_fmp12.xml`, UTF-16
    /// LE with a BOM, `<?xml version="1.0"?>`, tabs and LF, the summary's
    /// elements in §2.1.3's order, the detail's catalogues in order.
    #[test]
    fn xml_report() {
        let files = report(true, [true; 7]);
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let f = d.name.clone();
        let names: Vec<&str> = files.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(names, ["R5_HTML.xml".to_string(), format!("{f}_fmp12.xml")]);
        for (_, b) in &files {
            assert_eq!(&b[..2], &[0xFF, 0xFE]);
        }
        let s = text(&files, "R5_HTML.xml");
        let v = env!("CARGO_PKG_VERSION");
        let db = &d.db;
        let head = format!(
            "<?xml version=\"1.0\"?>\n<FMPReport creationTime=\"18:21:23\" creationDate=\"14/12/2026\" type=\"Summary\" version=\"{v}\">\n\t<File link=\".//{f}_fmp12.xml\" name=\"{f}.fmp12\" path=\"\">\n\t\t<BaseTables count=\"{}\"/>\n\t\t<Tables count=\"{}\"/>\n\t\t<Relationships count=\"{}\"/>\n",
            db.tables.len(),
            db.occurrences.len(),
            db.relationships.len()
        );
        assert!(s.starts_with(&head), "{s}");
        let order = [
            "BaseTables",
            "Tables",
            "Relationships",
            "Accounts",
            "Privileges",
            "ExtendedPrivileges",
            "FileAccess",
            "Layouts",
            "Scripts",
            "ValueLists",
            "CustomFunctions",
            "FileReferences",
            "CustomMenuSets",
            "CustomMenus",
        ];
        let at: Vec<usize> = order
            .iter()
            .map(|e| s.find(&format!("<{e} ")).unwrap())
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]));
        assert!(s.ends_with("\t</File>\n</FMPReport>\n"));
        assert!(!s.contains('\r'));
        let r = text(&files, &format!("{f}_fmp12.xml"));
        assert!(r.starts_with(&format!(
            "<?xml version=\"1.0\"?>\n<FMPReport link=\"R5_HTML.xml\" creationTime=\"18:21:23\" creationDate=\"14/12/2026\" type=\"Report\" version=\"{v}\">"
        )));
        let cats = [
            "BaseTableCatalog",
            "BaseDirectoryCatalog",
            "RelationshipGraph",
            "LayoutCatalog",
            "ValueListCatalog",
            "ScriptCatalog",
            "AccountCatalog",
            "PrivilegesCatalog",
            "ExtendedPrivilegeCatalog",
            "AuthFileCatalog",
            "CustomFunctionCatalog",
            "ExternalDataSourcesCatalog",
            "CustomMenuSetCatalog",
            "CustomMenuCatalog",
            "<Options>",
            "ThemeCatalog",
        ];
        let at: Vec<usize> = cats
            .iter()
            .map(|c| {
                let tag = if c.starts_with('<') {
                    c.to_string()
                } else {
                    format!("<{c}")
                };
                r.find(&format!("\n\t\t{tag}"))
                    .unwrap_or_else(|| panic!("{c}"))
            })
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        let t = &db.tables[0];
        assert!(r.contains(&format!(
            "<BaseTable id=\"{}\" records=\"{}\" comment=\"\" name=\"{}\">",
            t.id,
            t.records.len(),
            t.name
        )));
        assert!(r.contains("<JoinPredicate type=\"Equal\">"));
        assert!(
            r.contains("<Object type=\"Field\""),
            "layout objects as on the clipboard"
        );
    }

    #[test]
    fn calc_chunks() {
        assert_eq!(
            chunks("Length ( fnd::eE ) + Get ( UUID )"),
            [
                (true, "Length".to_string()),
                (false, " ( fnd::eE ) + ".into()),
                (true, "Get".into()),
                (false, " ( UUID )".into()),
            ]
        );
    }

    /// Nothing is written outside the folder given; the files land there.
    #[test]
    fn writes_into_folder() {
        let dir = std::env::temp_dir().join(format!("bc_ddr_{}", std::process::id()));
        let files = report(false, [true; 7]);
        write(&dir, &files).unwrap();
        for (rel, b) in &files {
            assert_eq!(&std::fs::read(dir.join(rel)).unwrap(), b);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
