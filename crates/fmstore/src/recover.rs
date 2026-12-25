//! STO-06 v1.0: *Contrôler la cohérence…* and *Récupérer…*.
//!
//! - [`check`]: the consistency check over pages 1 … N−1 (§2.2), with its
//!   log lines and alert ([`CheckReport`]). Data is never decoded beyond
//!   the first entry of a page, so a flipped data byte passes (K11).
//! - [`recover`]: a recovery with [`Options`] (§2.3, §2.4), giving the new
//!   file's bytes and a [`Report`], or an [`Error`] and no file. The source
//!   is only read. [`Locks`] keeps the sources an as-is failure locked
//!   (300 on the next attempt).
//! - [`append_log`]: `Recuperer.log` next to the file (§2.5), appended,
//!   UTF-8 with BOM, CR LF, tab-separated, through the runtime's
//!   [`FileSystem`].
//!
//! Rules chosen where the spec gives only its own file's lines (🔸):
//! - **Link names.** FileMaker's messages call offset 0x04 the *previous*
//!   link and 0x08 the *next* one (its chain starts at page 2). The check
//!   walks the leaf chain from the lowest leaf along 0x08; at each page `q`
//!   reached from `p`, 0x04 must be `p`, else 8437 « page q, lien de page
//!   précédente v incorrect » (v = the 0x04 value, `q` when 0), and the
//!   next step is not compared (resync). A page whose 0x08 names itself is
//!   8438. A link outside the file ends the walk silently (8441 covers it).
//! - **8444**: each index entry's start against its child's first item: not
//!   above it, the next entry's above it (FileMaker leaves the entry as it
//!   is when it deletes the page's first items, and its own check accepts
//!   it; the empty sentinel only needs a first item). **8433**: for the index
//!   entries in key order, a page's 0x08 must name the next entry's page
//!   (0 for the last); after an entry naming a missing page, every later
//!   entry is 8433 « … mais à la page 0 ». **8430**: page 1's 0x08 ≠ N − 1.
//!   **8440**: free count above 4 076, non-zero bytes after the data, a
//!   kind not below page 1's, or a stream that does not decode. A page
//!   marked free ([`KIND_FREE`]) is sound: FileMaker notes it (8432) and
//!   ends without a problem.
//! - **Bad blocks** (🔸 §5): the distinct pages charged: 8444, 8440 the
//!   data page, 8437 / 8438 the page named, 8430 / 8441 / 8433 page 1.
//!   This gives the spec's counts for K01–K13.
//! - **Recovery output.** Every mode is rebuilt compactly with
//!   [`build_items`] (full pages, counter restarted at
//!   [`crate::copies::LOW_COUNTER`]), except *Analyser les blocs* with both
//!   analysis boxes off: the kept pages are then copied as they are, in key
//!   order, with their stamps, under a new page 1 (not compacted, the
//!   counter below the stamps, R14). 🔸 The spec's default output (51) is
//!   less dense than its logical copy (48); no fill rule is given, so both
//!   use full pages here. The as-is copy (51 pages, 🔸 §5) is the same
//!   rebuild, and fails (807) on any page the default mode would leave out.
//! - **Pages left out** in key order: a page whose first item is not above
//!   the previous kept page's last item overlaps (« données se
//!   chevauchant », logged as 8452 🔸); a kind not below page 1's is
//!   « en-tête impossible à charger » (8452 🔸). Empty leaves give nothing.
//! - **Cached settings** removed: per occurrence keys `07`, `84`, `85`, and
//!   `02/5D` (the STO-07 clone's remembered finds and import/export
//!   settings). The other cached settings have no known storage: only
//!   their log lines are written.
//! - **Indexes**: *Maintenant* rebuilds every index on disk (REC-05 full
//!   rebuild, in the field's index language; a language without a code is
//!   left as is). *Plus tard* 🔸 drops them (`t/01`), to be rebuilt when
//!   needed; the box off leaves them as they are.
//! - **Boxes** 🔸: schema covers fonts, tables, occurrences and fields;
//!   structure covers value lists, themes, layouts, scripts and menus. The
//!   security catalogues (out of scope) are not listed. *Contourner…* has
//!   no storage effect.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use crate::copies::{CopyKind, LOW_COUNTER, save_copy};
use crate::fields::{flagged_subs, read_fc};
use crate::header::{Header, PAGE_SIZE, max_page_stamp};
use crate::index::{
    Index, Lang, field_node, indexed_fields, keep_subs, key_type, read_from, rebuild, write_to,
};
use crate::pages::{DATA_LEN, KIND_LEAF, PAGE_HEADER_LEN, Page, ROOT_PAGE, page_count};
use crate::runtime::FileSystem;
use crate::stream::{Event, Key, decode, decode_index};
use crate::tables::{Items, OCCURRENCES, TABLES, base, key_number, parse_key_number, read_cat};
use crate::tree::{ItemKey, Start, build_items, encode_entries, index_entries, referenced_pages};
use crate::update::Layout;

/// The log's file name, in the folder of the checked or recovered file.
pub const LOG_NAME: &str = "Recuperer.log";
/// The log's header line (§2.5).
pub const LOG_HEADER: &str = "Horodatage\tNomFichier\tErreur\tMessage";

pub const CHECK_OK: &str = "Le contrôle de cohérence n'a détecté aucun problème.";
pub const CHECK_FAILED: &str = "Avertissement : le contrôle de cohérence a détecté des problèmes au niveau de ce fichier. Utilisez la fonction de récupération de fichier pour générer un nouveau fichier et reconstituer le schéma ou la structure.";
pub const RECOVER_OK: &str = "La fonction de récupération a constitué une nouvelle base de données sans qu'aucun problème soit détecté. Vous pouvez commencer à utiliser cette nouvelle base de données ; toutefois, contrôlez soigneusement les résultats et prenez soin d'effectuer des sauvegardes régulières de vos bases de données.";
/// « ficher » sic (§2.3).
pub const RECOVER_WARNING: &str = "AVERTISSEMENT : des problèmes ont été détectés lors de la récupération de la base de données. Consultez le fichier Recuperer.log pour connaître l'emplacement et la gravité des problèmes. N'utilisez PAS le ficher récupéré ; copiez uniquement les données les plus récentes de ce fichier dans une copie de sauvegarde du fichier d'origine.";
/// The as-is alert (§2.4), also used whenever the analysis was partial.
pub const RECOVER_PARTIAL: &str = "La fonction de récupération a constitué une nouvelle base de données sans qu'aucun problème soit détecté. Toutefois, étant donné que les blocs de données, le schéma et la structure n'ont pas été complètement analysés et reconstitués, des problèmes peuvent subsister dans la nouvelle base de données. La solution la plus sûre consiste à copier les données les plus récentes du fichier récupéré dans une copie de sauvegarde du fichier d'origine au lieu de continuer à utiliser le fichier récupéré. Il est possible d'obtenir de meilleurs résultats en utilisant la commande Récupérer pour reconstituer les blocs de données, le schéma et la structure.";
pub const BETTER_RESULTS: &str = "Il est possible d'obtenir de meilleurs résultats en utilisant la commande Récupérer pour reconstituer les blocs de données, le schéma et la structure.";
pub const RECOVER_NOTE: &str = "Remarque : la fonction de récupération ne vérifie que les blocs de données du fichier et génère un nouveau fichier à partir de ces données. Le contrôle de cohérence vérifie tous les blocs du fichier et peut détecter davantage de problèmes dans le fichier d'origine que la fonction de récupération.";
/// 808 (K13).
pub const ACCESS_DAMAGED: &str = "Les autorisations d'accès du fichier ont été endommagées ou altérées. Si vous ne parvenez pas à résoudre le problème, contactez le support technique de Claris.";
/// 300.
pub const LOCKED: &str = "Le fichier est verrouillé ou en cours d'utilisation.";
/// The confirmation shown first when both analysis boxes are off (§2.1).
pub const CONFIRM_NO_ANALYSIS: &str = "Vous avez choisi d'analyser et de reconstituer le schéma ou la structure du fichier uniquement. Le fichier généré ne doit donc être utilisé que pour extraire des données ou des objets.";

/// Codes of §2.6.
pub const CHECK_FAILED_CODE: u16 = 805;
pub const AS_IS_FAILED: u16 = 807;
pub const MISSING_PAGE: u16 = 808;
pub const FILE_LOCKED: u16 = 300;
pub const END_OF_FILE: u16 = 8430;
pub const INDEX_LEADS_ELSEWHERE: u16 = 8433;
pub const PREVIOUS_LINK: u16 = 8437;
pub const NEXT_LINK: u16 = 8438;
pub const STRUCTURE: u16 = 8440;
pub const MISSING_DATA: u16 = 8441;
pub const INDEX_ENTRY: u16 = 8444;
pub const ZERO_HEADER_SKIPPED: u16 = 8451;
pub const STRUCTURE_SKIPPED: u16 = 8452;
pub const RECOVERY_WARNING: u16 = 8495;
pub const BLOCKS_FAILED: u16 = 20404;

/// One event of the log: 0 for information, otherwise the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub code: u16,
    pub message: String,
}

fn info(lines: &mut Vec<LogLine>, message: impl Into<String>) {
    lines.push(LogLine {
        code: 0,
        message: message.into(),
    });
}

fn error(lines: &mut Vec<LogLine>, code: u16, message: impl fmt::Display) {
    lines.push(LogLine {
        code,
        message: format!("ERREUR : {message}"),
    });
}

/// The default name of the recovered file: `<name> Récupéré.fmp12`.
pub fn output_name(source: &str) -> String {
    let stem = source.strip_suffix(".fmp12").unwrap_or(source);
    format!("{stem} Récupéré.fmp12")
}

// ---------------------------------------------------------------- check --

/// The outcome of [`check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    /// T: pages 1 … N−1.
    pub total: u32,
    /// B: distinct pages found bad.
    pub bad: u32,
    /// The error lines, in order.
    pub errors: Vec<LogLine>,
    /// The largest stamp, when the counter is below it (logged, not a
    /// problem, not written).
    pub reset_counter: Option<u32>,
}

impl CheckReport {
    pub fn ok(&self) -> bool {
        self.bad == 0
    }

    pub fn codes(&self) -> Vec<u16> {
        self.errors.iter().map(|l| l.code).collect()
    }

    /// The result alert with its summary (§2.2).
    pub fn alert(&self) -> String {
        let main = if self.ok() { CHECK_OK } else { CHECK_FAILED };
        format!(
            "{main}\n\nRécapitulatif du contrôle de cohérence:\n  {t} blocs au total.\n  {t} blocs traités.\n  {b} blocs incorrects.",
            t = self.total,
            b = self.bad
        )
    }

    /// The whole log of the check (§2.5); `unclean` for the automatic
    /// check at opening after an improper close.
    pub fn log_lines(&self, unclean: bool) -> Vec<LogLine> {
        let t = self.total;
        let mut out = Vec::new();
        let on = if unclean {
            " sur un fichier incorrectement fermé"
        } else {
            ""
        };
        info(
            &mut out,
            format!("*** Contrôle de cohérence démarré{on}, {t} bloc(s) à contrôler au total"),
        );
        out.extend(self.errors.iter().cloned());
        if let Some(n) = self.reset_counter {
            info(
                &mut out,
                format!("Réinitialiser numéro de séquence de bloc maximum à {n}"),
            );
        }
        if self.ok() {
            info(
                &mut out,
                format!("*** Contrôle de cohérence terminé, {t} bloc(s) contrôlé(s)"),
            );
        } else {
            out.push(LogLine {
                code: CHECK_FAILED_CODE,
                message: format!(
                    "ECHEC du contrôle de cohérence ; {} bloc(s) incorrect(s) trouvé(s) sur {t} contrôlé(s)",
                    self.bad
                ),
            });
        }
        out
    }
}

/// The kind of a page FileMaker freed: no data, no links.
const KIND_FREE: u16 = 0xFFFF;

/// Page `p` passes the structure test of 8440: [`structure_ok`], or a
/// zeroed header (not page 1), or no such page.
pub(crate) fn page_sound(file: &[u8], p: u32) -> bool {
    Page::at(file, p)
        .is_none_or(|page| (p != ROOT_PAGE && zero_header(&page)) || structure_ok(file, &page))
}

fn zero_header(p: &Page<'_>) -> bool {
    p.bytes()[..PAGE_HEADER_LEN].iter().all(|&b| b == 0)
}

/// A page's structure (§2.2): free count, zero tail, a kind below page 1's
/// (page 1: not a leaf), and a stream that decodes.
fn structure_ok(file: &[u8], p: &Page<'_>) -> bool {
    if p.number() != ROOT_PAGE && p.kind() == KIND_FREE {
        return p.data().is_empty() && p.bytes()[PAGE_HEADER_LEN..].iter().all(|&b| b == 0);
    }
    let root_kind = Page::at(file, ROOT_PAGE).map_or(1, |r| r.kind());
    let kind_ok = if p.number() == ROOT_PAGE {
        p.kind() != KIND_LEAF
    } else {
        p.kind() < root_kind
    };
    kind_ok
        && usize::from(p.free()) <= DATA_LEN
        && p.bytes()[PAGE_HEADER_LEN + p.data().len()..]
            .iter()
            .all(|&b| b == 0)
        && if p.kind() == KIND_LEAF {
            decode(p.data()).is_ok()
        } else {
            decode_index(p.data()).is_ok()
        }
}

/// The first item of a leaf, read leniently: the stream up to its first
/// undecodable instruction. `None` for a zeroed header or no item.
fn first_item(p: &Page<'_>) -> Option<ItemKey> {
    if zero_header(p) {
        return None;
    }
    let d = p.data();
    let instrs = match decode(d) {
        Ok(i) => i,
        Err(e) => decode(&d[..e.offset]).ok()?,
    };
    instrs.into_iter().find_map(|i| match i.event {
        Event::Value { key, .. } => {
            let mut full = i.path;
            full.push(key);
            Some(ItemKey::value(full))
        }
        Event::Marker => Some(ItemKey::marker(i.path)),
        _ => None,
    })
}

/// A leaf entry of the index: its parent, start, child page, and whether
/// the child exists.
struct LeafRef {
    parent: u32,
    start: Start,
    page: u32,
    present: bool,
}

/// The index flattened to its leaf entries in key order (descending into
/// index pages of the level below, each once: `seen`).
fn leaf_refs(
    file: &[u8],
    page: &Page<'_>,
    out: &mut Vec<LeafRef>,
    depth: u8,
    seen: &mut BTreeSet<u32>,
) {
    let Ok(entries) = index_entries(page) else {
        return;
    };
    for e in entries {
        let child = Page::at(file, e.child);
        match child {
            Some(c)
                if page.kind() >= 2
                    && c.kind().checked_add(1) == Some(page.kind())
                    && depth < 8
                    && seen.insert(e.child) =>
            {
                leaf_refs(file, &c, out, depth + 1, seen);
            }
            _ => out.push(LeafRef {
                parent: page.number(),
                start: e.start,
                page: e.child,
                present: child.is_some() && e.child >= 2,
            }),
        }
    }
}

/// The consistency check (§2.2, §4) over pages 1 … N−1. See the module
/// notes for the rules.
pub fn check(file: &[u8]) -> CheckReport {
    let n = page_count(file);
    let total = (n as u32).saturating_sub(1);
    let mut errors = Vec::new();
    let mut bad = BTreeSet::new();
    let mut charge = |errors: &mut Vec<LogLine>, page: u32, code: u16, msg: String| {
        bad.insert(page);
        error(errors, code, msg);
    };
    let last = (n as u32).saturating_sub(1);
    let mut refs = Vec::new();
    match Page::at(file, ROOT_PAGE) {
        Some(root) => {
            if root.last_page() != last {
                charge(
                    &mut errors,
                    ROOT_PAGE,
                    END_OF_FILE,
                    format!(
                        "la dernière page {} ne correspond pas à la page de fin de fichier {last}",
                        root.last_page()
                    ),
                );
            }
            leaf_refs(file, &root, &mut refs, 0, &mut BTreeSet::new());
        }
        None => charge(
            &mut errors,
            ROOT_PAGE,
            MISSING_DATA,
            "la page d'index 1 pointe vers des données manquantes page 1".into(),
        ),
    }
    // Index entries against the pages they name.
    for (i, r) in refs.iter().enumerate() {
        if !r.present {
            charge(
                &mut errors,
                r.parent,
                MISSING_DATA,
                format!(
                    "la page d'index {} pointe vers des données manquantes page {}",
                    r.parent, r.page
                ),
            );
            continue;
        }
        let first = Page::at(file, r.page).and_then(|p| first_item(&p));
        let matches = match (&first, &r.start) {
            (None, _) => false,
            (Some(_), s) if *s == Start::LOWEST => true,
            (Some(first), s) => {
                s.le_item(first) && refs.get(i + 1).is_none_or(|x| !x.start.le_item(first))
            }
        };
        if !matches {
            charge(
                &mut errors,
                r.page,
                INDEX_ENTRY,
                format!(
                    "l'entrée d'index de la page {} ne correspond pas à la première feuille de la page de données {}",
                    r.parent, r.page
                ),
            );
        }
    }
    // Structure of every page.
    for p in 1..n as u32 {
        if page_sound(file, p) {
            continue;
        }
        charge(
            &mut errors,
            p,
            STRUCTURE,
            format!("page {p}, structure incorrecte"),
        );
    }
    // The leaf chain from the lowest leaf along 0x08.
    let start = refs.first().filter(|r| r.present).map_or(2, |r| r.page);
    let mut seen = vec![false; n];
    let (mut p, mut q, mut resync) = (0u32, start, false);
    while q >= 2 && (q as usize) < n && !std::mem::replace(&mut seen[q as usize], true) {
        let Some(page) = Page::at(file, q) else {
            break;
        };
        if !resync && page.next() != p {
            let v = if page.next() == 0 { q } else { page.next() };
            charge(
                &mut errors,
                q,
                PREVIOUS_LINK,
                format!("page {q}, lien de page précédente {v} incorrect"),
            );
            resync = true;
        } else {
            resync = false;
        }
        (p, q) = (q, page.previous());
    }
    for p in 2..n as u32 {
        if Page::at(file, p).is_some_and(|pg| !zero_header(&pg) && pg.previous() == p) {
            charge(
                &mut errors,
                p,
                NEXT_LINK,
                format!("page {p}, lien de page suivante {p} incorrect"),
            );
        }
    }
    // The index order against the 0x08 links.
    let mut lost = false;
    for (i, r) in refs.iter().enumerate() {
        if !r.present {
            lost = true;
            continue;
        }
        let actual = if lost {
            Some(0)
        } else {
            let expected = refs.get(i + 1).map_or(0, |x| x.page);
            let got = Page::at(file, r.page).map_or(0, |p| p.previous());
            (got != expected).then_some(got)
        };
        if let Some(x) = actual {
            charge(
                &mut errors,
                ROOT_PAGE,
                INDEX_LEADS_ELSEWHERE,
                format!(
                    "l'index ne mène pas à la première entrée de la page {}, mais à la page {x}",
                    r.page
                ),
            );
        }
    }
    let stamp = max_page_stamp(file);
    let counter = Header::parse(file).map_or(u128::MAX, |h| h.counter());
    let reset_counter = (counter >> 32 == 0 && counter < u128::from(stamp)).then_some(stamp);
    CheckReport {
        total,
        bad: bad.len() as u32,
        errors,
        reset_counter,
    }
}

// -------------------------------------------------------------- options --

/// *Générer un nouveau fichier* (§2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// *Copier les blocs de fichier tels quels*.
    AsIs,
    /// *Copier la structure logique (identique à Copie compactée)*.
    Logical,
    /// *Analyser les blocs et reconstituer le fichier (omettre les blocs
    /// incorrects)*, the default.
    Rebuild,
}

/// *Reconstituer les index de rubrique*: *Maintenant* / *Plus tard* 🔸.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexTiming {
    Now,
    Later,
}

/// *Options de récupération avancées* (§2.1), defaults in bold there.
/// Remembering them between recoveries is the application's business.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub mode: Mode,
    /// *Analyser les données d'enregistrement et reconstituer les rubriques
    /// et les tables (schéma)*.
    pub schema: bool,
    /// *Analyser et reconstituer les scripts, les modèles, etc.
    /// (structure)*.
    pub structure: bool,
    /// *Reconstituer les index de rubrique*.
    pub indexes: bool,
    pub index_timing: IndexTiming,
    /// *Supprimer les paramètres mis en cache*.
    pub clear_cache: bool,
    /// *Contourner le script et le modèle de démarrage* 🔸 (no storage
    /// effect).
    pub bypass_startup: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Rebuild,
            schema: true,
            structure: true,
            indexes: true,
            index_timing: IndexTiming::Now,
            clear_cache: true,
            bypass_startup: false,
        }
    }
}

impl Options {
    /// Every box off (R14).
    pub fn all_off(mode: Mode) -> Self {
        Self {
            mode,
            schema: false,
            structure: false,
            indexes: false,
            index_timing: IndexTiming::Now,
            clear_cache: false,
            bypass_startup: false,
        }
    }

    /// The §2.1 confirmation ([`CONFIRM_NO_ANALYSIS`]) comes first.
    pub fn needs_confirmation(&self) -> bool {
        !self.schema && !self.structure
    }

    fn compacted(&self) -> bool {
        self.mode != Mode::Rebuild || self.schema || self.structure
    }
}

// ------------------------------------------------------------- recovery --

/// Pages left out, by reason (the counts of the warning, §2.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skipped {
    pub structure: usize,
    pub zero_header: usize,
    pub overlapping: usize,
    pub unloadable: usize,
}

impl Skipped {
    pub fn total(&self) -> usize {
        self.structure + self.zero_header + self.overlapping + self.unloadable
    }
}

/// A successful recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub output_name: String,
    pub options: Options,
    /// P: data pages read and rebuilt.
    pub pages: usize,
    pub skipped: Skipped,
    /// The output was compacted (not when both analysis boxes are off).
    pub compacted: bool,
    pub size: usize,
    pub lines: Vec<LogLine>,
}

impl Report {
    fn main(&self) -> &'static str {
        let partial = self.options.mode != Mode::Rebuild || self.options.needs_confirmation();
        match (self.skipped.total() > 0, partial) {
            (true, _) => RECOVER_WARNING,
            (false, true) => RECOVER_PARTIAL,
            (false, false) => RECOVER_OK,
        }
    }

    /// « Blocs de fichier : … ».
    pub fn blocks_line(&self) -> String {
        match self.options.mode {
            Mode::AsIs => "Blocs de fichier : copiés tels quels.".into(),
            Mode::Logical => "Blocs de fichier : structure logique copiée.".into(),
            Mode::Rebuild => format!(
                "Blocs de fichier : {} blocs analysés et reconstitués, {} blocs de données incorrects ignorés.",
                self.pages,
                self.skipped.total()
            ),
        }
    }

    pub fn schema_line(&self) -> &'static str {
        if self.options.schema {
            "Schéma : rubriques et tables analysées, 0 éléments modifiés."
        } else {
            "Schéma : non analysé."
        }
    }

    pub fn structure_line(&self) -> &'static str {
        if self.options.structure {
            "Structure : analysée ; 0 éléments modifiés."
        } else {
            "Structure : non analysée."
        }
    }

    pub fn index_line(&self) -> &'static str {
        match (self.options.indexes, self.options.index_timing) {
            (false, _) => "Index de rubrique : non modifiés.",
            (true, IndexTiming::Now) => "Index de rubrique : reconstitués.",
            // 🔸 not observed.
            (true, IndexTiming::Later) => {
                "Index de rubrique : seront reconstitués en fonction des besoins."
            }
        }
    }

    /// The result alert with « Résultats de la récupération : » (§2.3).
    pub fn alert(&self) -> String {
        let mut s = format!(
            "{}\n\nRésultats de la récupération :\n  {}\n  {}\n  {}\n  {}",
            self.main(),
            self.blocks_line(),
            self.schema_line(),
            self.structure_line(),
            self.index_line()
        );
        if self.main() == RECOVER_WARNING && self.options.needs_confirmation() {
            s.push_str("\n\n");
            s.push_str(BETTER_RESULTS);
        }
        s
    }
}

/// A failed recovery: no file was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// 300, 807 or 808.
    pub code: u16,
    pub alert: String,
    pub lines: Vec<LogLine>,
    /// The source stays locked for the session (as-is failure, §2.4).
    pub locks_source: bool,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "recovery failed ({}): {}", self.code, self.alert)
    }
}

impl std::error::Error for Error {}

fn failed(source: &str) -> String {
    format!("la récupération de '{source}' a échoué")
}

/// The sources locked by a failed as-is copy in this session (§2.4).
#[derive(Debug, Clone, Default)]
pub struct Locks(BTreeSet<String>);

impl Locks {
    /// [`recover`], refused with 300 while `source` is locked; a failure
    /// that locks the source adds it.
    pub fn recover(
        &mut self,
        source: &str,
        file: &[u8],
        opts: &Options,
    ) -> Result<(Vec<u8>, Report), Error> {
        if self.0.contains(source) {
            let mut lines = Vec::new();
            info(
                &mut lines,
                format!("*** Récupération de '{source}' démarrée"),
            );
            error(&mut lines, FILE_LOCKED, failed(source));
            return Err(Error {
                code: FILE_LOCKED,
                alert: LOCKED.into(),
                lines,
                locks_source: true,
            });
        }
        let r = recover(source, file, opts);
        if let Err(e) = &r
            && e.locks_source
        {
            self.0.insert(source.to_string());
        }
        r
    }

    pub fn is_locked(&self, source: &str) -> bool {
        self.0.contains(source)
    }
}

/// The French name and number of what a full key holds, for « La page
/// ignorée commence par des données du type : … » (🔸 names chosen from
/// the catalogue keys; the number is the entry's id when there is one).
fn data_type(full: &[Key]) -> String {
    let id = full.get(2).and_then(|k| parse_key_number(k)).unwrap_or(0);
    let name = match full.first().map(Vec::as_slice) {
        Some([0x02]) => "fichier",
        Some([0x03]) => match full.get(1).map(Vec::as_slice) {
            Some([0x11]) => "alias de table",
            _ => "table",
        },
        Some([0x04]) => "modèle",
        Some([0x06]) => "thème",
        Some([0x10]) => "fonction personnalisée",
        Some([0x11]) => "script",
        Some([0x19]) => "police",
        Some([0x21]) => "liste de valeurs",
        Some([0x40]) => "jeu de menus personnalisés",
        Some([0x41]) => "menu personnalisé",
        Some(k) if parse_key_number(k).is_some_and(|n| n >= 128) => {
            return format!("données de table({})", parse_key_number(k).unwrap_or(0));
        }
        _ => "inconnu",
    };
    format!("{name}({id})")
}

/// A data page kept by the block analysis.
struct Kept {
    number: u32,
    items: Vec<(ItemKey, Vec<u8>)>,
}

/// Reads pages 2 … N−1 as data pages, ignoring the chain (§2.3); index
/// pages are skipped silently. Returns the kept pages in key order.
fn analyse_blocks(file: &[u8], lines: &mut Vec<LogLine>, skipped: &mut Skipped) -> Vec<Kept> {
    let n = page_count(file);
    let mut index_type: BTreeMap<u32, String> = BTreeMap::new();
    if let Some(root) = Page::at(file, ROOT_PAGE) {
        let mut refs = Vec::new();
        leaf_refs(file, &root, &mut refs, 0, &mut BTreeSet::new());
        for r in refs {
            index_type.insert(r.page, data_type(r.start.key()));
        }
    }
    let root_kind = Page::at(file, ROOT_PAGE).map_or(1, |r| r.kind());
    let mut leaves = Vec::new();
    let skip = |lines: &mut Vec<LogLine>, page: &Page<'_>, code: u16, what: &str| {
        let p = page.number();
        error(lines, code, format!("page {p}, {what}, élément ignoré"));
        let ty = first_item(page)
            .map(|i| data_type(&i.full))
            .or_else(|| index_type.get(&p).cloned())
            .unwrap_or_else(|| "inconnu(0)".into());
        info(
            lines,
            format!("La page ignorée commence par des données du type : {ty}"),
        );
    };
    for p in 2..n as u32 {
        let Some(page) = Page::at(file, p) else {
            continue;
        };
        if zero_header(&page) {
            skipped.zero_header += 1;
            skip(
                lines,
                &page,
                ZERO_HEADER_SKIPPED,
                "en-tête rempli de zéros incorrect",
            );
        } else if page.kind() == KIND_FREE && structure_ok(file, &page) {
            // Marked free: nothing to keep, nothing lost.
        } else if page.kind() >= root_kind {
            skipped.unloadable += 1;
            skip(
                lines,
                &page,
                STRUCTURE_SKIPPED,
                "en-tête impossible à charger",
            );
        } else if page.kind() != KIND_LEAF {
            // An index page: rebuilt, not data.
        } else if !structure_ok(file, &page) {
            skipped.structure += 1;
            skip(lines, &page, STRUCTURE_SKIPPED, "structure incorrecte");
        } else if let Ok(items) = crate::tree::leaf_items(&page) {
            leaves.push((page, items));
        }
    }
    leaves.retain(|(_, items)| !items.is_empty());
    leaves.sort_by(|a, b| a.1[0].0.cmp(&b.1[0].0));
    let mut kept: Vec<Kept> = Vec::new();
    for (page, items) in leaves {
        let overlaps = kept
            .last()
            .and_then(|k| k.items.last())
            .is_some_and(|(last, _)| items[0].0 <= *last);
        if overlaps {
            skipped.overlapping += 1;
            skip(lines, &page, STRUCTURE_SKIPPED, "données se chevauchant");
            continue;
        }
        kept.push(Kept {
            number: page.number(),
            items,
        });
    }
    kept
}

/// The cached settings (§2.5 step 6): removed from `m` where their
/// storage is known (module notes), and logged.
fn clear_cache(m: &mut Items, lines: &mut Vec<LogLine>) {
    let occs: Vec<Key> = read_cat(m, &base(&OCCURRENCES))
        .entries
        .keys()
        .filter_map(|&id| key_number(id))
        .collect();
    for o in &occs {
        for sub in [0x07u8, 0x84, 0x85] {
            crate::tables::remove_under(m, &[o.clone(), vec![sub]]);
        }
    }
    crate::tables::remove_under(m, &[vec![0x02], vec![0x5D]]);
    for l in [
        "Dernier format de page utilisé supprimé",
        "Derniers paramètres d'impression utilisés supprimés",
        "Dernières valeurs par défaut de mise en forme de modèle utilisées supprimées",
        "Derniers paramètres de la fenêtre utilisés supprimés",
        "Derniers ordres d'importation utilisés supprimés",
        "Derniers ordres d'exportation utilisés supprimés",
        "Derniers ordres de tri utilisés supprimés",
        "Derniers jeux de requêtes utilisés supprimés",
        "Derniers jeux trouvés utilisés supprimés",
    ] {
        info(lines, l);
    }
}

/// One rebuilt index: (field name, keys now, pairs changed).
type IndexLine = (String, usize, usize);

fn pairs(i: &Index) -> BTreeSet<(crate::index::Sub, Key, u32)> {
    i.iter()
        .flat_map(|((s, k), ids)| ids.iter().map(move |&id| (*s, k.clone(), id)))
        .collect()
}

/// Rebuilds (or, *Plus tard*, drops) every index on disk; per table id,
/// the log facts of each rebuilt index.
fn rebuild_indexes(m: &mut Items, timing: IndexTiming) -> BTreeMap<u32, Vec<IndexLine>> {
    let tables: Vec<u32> = read_cat(m, &base(&TABLES))
        .entries
        .keys()
        .copied()
        .collect();
    let mut out = BTreeMap::new();
    for id in tables {
        let Some(t) = key_number(id) else {
            continue;
        };
        if timing == IndexTiming::Later {
            crate::tables::remove_under(m, &[t.clone(), vec![crate::index::INDEXES]]);
            continue;
        }
        let fc = read_fc(m, &t);
        let mut lines = Vec::new();
        for f in indexed_fields(m, &t) {
            let field = fc.fields.get(&u32::from(f));
            let lang = if key_type(m, &t, f).is_some() {
                Some(Lang::Unicode)
            } else {
                field.and_then(|x| x.options().index_lang().lang())
            };
            let (Some(lang), Ok(node)) = (lang, field_node(&t, f)) else {
                continue;
            };
            let (Ok(old), Ok(mut new)) = (read_from(m, &node), rebuild(m, &t, f, lang)) else {
                continue;
            };
            keep_subs(&mut new, &flagged_subs(m, &t, u32::from(f)));
            let (a, b) = (pairs(&old), pairs(&new));
            let diff = a.symmetric_difference(&b).count();
            write_to(m, &node, &new, key_type(m, &t, f).is_some());
            lines.push((
                field.map(|x| x.name.clone()).unwrap_or_default(),
                new.len(),
                diff,
            ));
        }
        out.insert(id, lines);
    }
    out
}

fn catalogue(lines: &mut Vec<LogLine>, plural: &str, element: &str, entries: &[(u32, String)]) {
    info(lines, format!("Récupération : catalogue de {plural}"));
    info(
        lines,
        format!(
            "Reconstitution de la liste d'ordre catalogue de {plural} : nom | personnalisé | type | référence rapide"
        ),
    );
    for (id, name) in entries {
        info(lines, format!("Récupération : {element} '{name}' ({id})"));
    }
}

fn omitted(lines: &mut Vec<LogLine>, plural: &str) {
    info(
        lines,
        format!("Récupération de catalogue de {plural} omise"),
    );
}

fn named<V>(
    m: Result<BTreeMap<u32, V>, impl Sized>,
    name: impl Fn(&V) -> String,
) -> Vec<(u32, String)> {
    m.map(|m| m.iter().map(|(&id, v)| (id, name(v))).collect())
        .unwrap_or_default()
}

/// The catalogue lines of §2.5 step 5, read from the rebuilt file `f`.
fn log_catalogues(
    f: &[u8],
    opts: &Options,
    indexes: &BTreeMap<u32, Vec<IndexLine>>,
    lines: &mut Vec<LogLine>,
) {
    let tables: Vec<(u32, String)> = crate::tables::read_catalog(f, &TABLES)
        .map(|c| c.list().iter().map(|e| (e.id, e.name.clone())).collect())
        .unwrap_or_default();
    if opts.schema {
        let fonts: Vec<(u32, String)> = crate::themes::read_fonts(f)
            .map(|m| {
                m.iter()
                    .map(|(&id, x)| (u32::from(id), x.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        catalogue(lines, "polices", "police", &fonts);
        catalogue(lines, "tables", "table", &tables);
        let occs = named(crate::occurrences::read_occurrences(f), |o| o.name.clone());
        catalogue(lines, "alias de table", "alias de table", &occs);
        info(lines, "Dépendances relationnelles supprimées");
        for (id, name) in &tables {
            let fields: Vec<(u32, String)> = crate::fields::read_fields(f, *id)
                .map(|c| c.fields.values().map(|x| (x.id, x.name.clone())).collect())
                .unwrap_or_default();
            catalogue(lines, "rubriques", "rubrique", &fields);
            info(
                lines,
                format!("Récupération des données pour la table '{name}'"),
            );
            info(lines, format!("Evaluation de la bibliothèque ({id})"));
        }
    } else {
        info(lines, "Récupération du schéma omise");
        for c in ["polices", "tables", "alias de table", "rubriques"] {
            omitted(lines, c);
        }
    }
    if opts.indexes && opts.index_timing == IndexTiming::Now {
        for (id, _) in &tables {
            for (name, n, d) in indexes.get(id).into_iter().flatten() {
                info(
                    lines,
                    format!(
                        "Index de valeurs reconstitué pour la rubrique '{name}' ; {n} élément(s) existe(nt) désormais et la différence par rapport à l'ancien index est {d}"
                    ),
                );
            }
        }
    } else if !opts.indexes {
        info(lines, "Récupération des index omise");
    }
    if opts.structure {
        let vls = named(crate::valuelists::read_value_lists(f), |v| v.name.clone());
        catalogue(lines, "listes de valeurs", "liste de valeurs", &vls);
        let themes = named(crate::themes::read_theme_catalogue(f), |t| t.name.clone());
        catalogue(lines, "thèmes", "thème", &themes);
        let layouts = named(crate::layouts::read_layouts(f), |l| l.name.clone());
        catalogue(lines, "modèles", "modèle", &layouts);
        info(
            lines,
            "Évaluation de la bibliothèque pour les modèles, les thèmes et le stock de données persistantes",
        );
        let scripts = named(crate::scripts::read_scripts(f), |s| s.name.clone());
        catalogue(lines, "scripts", "script", &scripts);
        let mut menus: Vec<(u32, String)> = crate::applang::current()
            .standard_menus
            .iter()
            .zip(1u32..)
            .map(|(n, id)| (id, format!("[{n}]")))
            .collect();
        menus.extend(
            named(crate::menus::read_menus(f), |x| x.name.clone())
                .into_iter()
                .filter(|(id, _)| *id > 24),
        );
        catalogue(lines, "menus personnalisés", "menu personnalisé", &menus);
        let mut sets = named(crate::menus::read_menu_sets(f), |x| x.name.clone());
        if sets.is_empty() {
            sets.push((
                crate::menus::STANDARD_SET,
                crate::menus::STANDARD_SET_NAME.into(),
            ));
        }
        catalogue(
            lines,
            "jeux de menus personnalisés",
            "jeu de menus personnalisés",
            &sets,
        );
    } else {
        for c in [
            "listes de valeurs",
            "thèmes",
            "modèles",
            "scripts",
            "menus personnalisés",
            "jeux de menus personnalisés",
        ] {
            omitted(lines, c);
        }
    }
}

/// The kept pages copied as they are, in key order, under a new page 1
/// (R14): links rewritten, stamps kept, the counter restarted low. `None`
/// when page 1 cannot hold the index.
fn raw_file(file: &[u8], kept: &[Kept]) -> Option<Vec<u8>> {
    let mut h = Header::parse(file).ok()?;
    h.set_counter(LOW_COUNTER);
    let n = kept.len() + 2;
    let mut out = vec![0u8; n * PAGE_SIZE];
    let mut entries = Vec::new();
    for (i, k) in kept.iter().enumerate() {
        let q = i as u32 + 2;
        let at = q as usize * PAGE_SIZE;
        let src = k.number as usize * PAGE_SIZE;
        out[at..at + PAGE_SIZE].copy_from_slice(&file[src..src + PAGE_SIZE]);
        let next = if i == 0 { 0 } else { q - 1 };
        let prev = if i + 1 == kept.len() { 0 } else { q + 1 };
        out[at + 4..at + 8].copy_from_slice(&next.to_be_bytes());
        out[at + 8..at + 12].copy_from_slice(&prev.to_be_bytes());
        let start = if i == 0 {
            Start::LOWEST
        } else {
            k.items[0].0.start()
        };
        entries.push((start, q));
    }
    if entries.is_empty() {
        return None;
    }
    let data = encode_entries(&entries).ok()?;
    if data.len() > DATA_LEN {
        return None;
    }
    let root = &mut out[PAGE_SIZE..2 * PAGE_SIZE];
    root[8..12].copy_from_slice(&(n as u32 - 1).to_be_bytes());
    root[12..14].copy_from_slice(&1u16.to_be_bytes());
    root[14..16].copy_from_slice(&((DATA_LEN - data.len()) as u16).to_be_bytes());
    root[16..20].copy_from_slice(&h.next_stamp().to_be_bytes());
    root[PAGE_HEADER_LEN..PAGE_HEADER_LEN + data.len()].copy_from_slice(&data);
    h.close();
    out[..PAGE_SIZE].copy_from_slice(h.page());
    Some(out)
}

/// The logical copy reads the tree: every leaf the index names must be
/// present, with a header and a sound structure (K10 fails, §2.4).
fn tree_sound(file: &[u8]) -> bool {
    let Some(root) = Page::at(file, ROOT_PAGE) else {
        return false;
    };
    let mut refs = Vec::new();
    leaf_refs(file, &root, &mut refs, 0, &mut BTreeSet::new());
    refs.iter().all(|r| {
        r.present
            && Page::at(file, r.page).is_some_and(|p| !zero_header(&p) && structure_ok(file, &p))
    })
}

/// `m` rebuilt into full pages (STO-07 compacted copy): counter = the
/// largest stamp, page 1's 0x08 = N − 1.
fn compact(file: &[u8], m: Items) -> Option<Vec<u8>> {
    let mut h = Header::parse(file).ok()?;
    h.set_counter(LOW_COUNTER);
    let items: Vec<_> = m.into_iter().collect();
    build_items(h, &items, Layout::default()).ok()
}

/// *Récupérer…* of `file`, named `source` (the log's NomFichier), with
/// `opts` (§2.3, §2.4). The output is named [`output_name`]. The source
/// is never changed. Errors: 808 when the index names a missing page (no
/// file), 807 when an as-is copy meets a damaged page (the source is
/// then locked, see [`Locks`]), 300 when the logical copy cannot read the
/// tree (after 20404).
pub fn recover(source: &str, file: &[u8], opts: &Options) -> Result<(Vec<u8>, Report), Error> {
    let out_name = output_name(source);
    let mut lines = Vec::new();
    info(
        &mut lines,
        format!("*** Récupération de '{source}' démarrée"),
    );
    info(
        &mut lines,
        match opts.mode {
            Mode::Rebuild => "Analyse des blocs et reconstitution du fichier...",
            Mode::AsIs => "Copie des blocs de fichier tels quels...",
            Mode::Logical => "Copie de la structure logique (Copie compactée)...",
        },
    );
    let fail = |mut lines: Vec<LogLine>, code: u16, alert: String, locks: bool| {
        error(&mut lines, code, failed(source));
        Err(Error {
            code,
            alert,
            lines,
            locks_source: locks,
        })
    };
    let n = page_count(file);
    if referenced_pages(file).is_ok_and(|r| r.iter().any(|&p| p as usize >= n)) {
        return fail(lines, MISSING_PAGE, ACCESS_DAMAGED.into(), false);
    }
    let not_fm = format!(
        "“{out_name}” n'est pas un document FileMaker ou ne peut être ouvert car il est très endommagé."
    );
    if Header::parse(file).is_err() {
        return fail(lines, AS_IS_FAILED, not_fm, false);
    }
    let mut skipped = Skipped::default();
    let (mut m, kept, pages): (Items, Vec<Kept>, usize) = match opts.mode {
        Mode::Logical => match crate::tables::items(file).ok().filter(|_| tree_sound(file)) {
            Some(m) => {
                let p = n.saturating_sub(2);
                (m, Vec::new(), p)
            }
            None => {
                error(
                    &mut lines,
                    BLOCKS_FAILED,
                    "la copie ou la reconstitution des blocs de fichier a échoué ; tester une autre option des Options de récupération avancées",
                );
                return fail(lines, FILE_LOCKED, LOCKED.into(), false);
            }
        },
        Mode::AsIs | Mode::Rebuild => {
            let mut scratch = Vec::new();
            let log = if opts.mode == Mode::AsIs {
                &mut scratch
            } else {
                &mut lines
            };
            let kept = analyse_blocks(file, log, &mut skipped);
            if opts.mode == Mode::AsIs && skipped.total() > 0 {
                return fail(lines, AS_IS_FAILED, not_fm, true);
            }
            let m: Items = kept.iter().flat_map(|k| k.items.iter().cloned()).collect();
            let p = kept.len();
            (m, kept, p)
        }
    };
    info(
        &mut lines,
        format!("Analyse terminée, {pages} page(s) à traiter trouvée(s)"),
    );
    info(
        &mut lines,
        format!("Reconstitution de {pages} page(s) traitée(s), achèvement de la fin du fichier"),
    );
    info(
        &mut lines,
        "Copie ou reconstitution des blocs de fichier terminée",
    );
    let indexes = if opts.indexes {
        rebuild_indexes(&mut m, opts.index_timing)
    } else {
        BTreeMap::new()
    };
    let mut cache_lines = Vec::new();
    if opts.clear_cache {
        clear_cache(&mut m, &mut cache_lines);
    }
    let compacted = opts.compacted();
    let raw = if compacted {
        None
    } else {
        raw_file(file, &kept)
    };
    let compacted = raw.is_none();
    let Some(out) = raw.or_else(|| compact(file, m)) else {
        return fail(lines, AS_IS_FAILED, not_fm, false);
    };
    log_catalogues(&out, opts, &indexes, &mut lines);
    lines.extend(cache_lines);
    let mut report = Report {
        output_name: out_name.clone(),
        options: *opts,
        pages,
        skipped,
        compacted,
        size: out.len(),
        lines: Vec::new(),
    };
    if skipped.total() > 0 {
        lines.push(LogLine {
            code: RECOVERY_WARNING,
            message: RECOVER_WARNING.into(),
        });
        info(&mut lines, report.blocks_line());
        for (what, k) in [
            ("structure incorrecte", skipped.structure),
            ("en-tête rempli de zéros", skipped.zero_header),
            ("données se chevauchant", skipped.overlapping),
            ("en-tête impossible à charger", skipped.unloadable),
        ] {
            info(&mut lines, format!("  blocs avec {what} : {k}"));
        }
    } else {
        info(&mut lines, report.main());
        info(&mut lines, RECOVER_NOTE);
    }
    info(&mut lines, report.schema_line());
    info(&mut lines, report.structure_line());
    info(
        &mut lines,
        format!(
            "La taille du fichier après la récupération est de {} octets",
            out.len()
        ),
    );
    info(
        &mut lines,
        format!("*** Récupération de '{out_name}' terminée"),
    );
    report.lines = lines;
    Ok((out, report))
}

/// The logical copy of the STO-07 compacted kind, for comparison.
pub fn logical_copy(file: &[u8]) -> Option<Vec<u8>> {
    save_copy(file, CopyKind::Compacted).ok()
}

// ------------------------------------------------------------------ log --

/// A local time with its offset, as the caller's clock gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millis: u16,
    /// Minutes east of UTC (+60 for `+0100`).
    pub offset_minutes: i16,
}

impl LogTime {
    /// The local time `ms` milliseconds after 1970-01-01 00:00 UTC, at
    /// `offset_minutes` east of UTC.
    pub fn from_unix_millis(ms: i64, offset_minutes: i16) -> Self {
        let local = ms + i64::from(offset_minutes) * 60_000;
        let (days, ms) = (local.div_euclid(86_400_000), local.rem_euclid(86_400_000));
        let (y, m, d) = cal15::cal::ymd(cal15::cal::serial(1970, 1, 1) + days);
        let s = ms / 1000;
        Self {
            year: y as i32,
            month: m as u8,
            day: d as u8,
            hour: (s / 3600) as u8,
            minute: (s / 60 % 60) as u8,
            second: (s % 60) as u8,
            millis: (ms % 1000) as u16,
            offset_minutes,
        }
    }
}

impl fmt::Display for LogTime {
    /// `YYYY-MM-DD HH:MM:SS.mmm ±HHMM`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let o = self.offset_minutes.unsigned_abs();
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {sign}{:02}{:02}",
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
            self.millis,
            o / 60,
            o % 60
        )
    }
}

/// The log text after `existing` (the file as it stands, if any): the BOM
/// and header line when it is new, then one line per event.
pub fn log_text(
    existing: Option<&[u8]>,
    file_name: &str,
    at: LogTime,
    lines: &[LogLine],
) -> Vec<u8> {
    let mut out = existing.unwrap_or_default().to_vec();
    if out.is_empty() {
        out.extend_from_slice("\u{FEFF}".as_bytes());
        out.extend_from_slice(LOG_HEADER.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    for l in lines {
        out.extend_from_slice(
            format!("{at}\t{file_name}\t{}\t{}\r\n", l.code, l.message).as_bytes(),
        );
    }
    out
}

/// Where the log of `file` lives: [`LOG_NAME`] in its folder.
pub fn log_path(file: &Path) -> PathBuf {
    file.with_file_name(LOG_NAME)
}

/// Appends `lines` to the log next to `file` (§2.5); `false` when it
/// cannot be written.
pub fn append_log(fs: &mut dyn FileSystem, file: &Path, at: LogTime, lines: &[LogLine]) -> bool {
    let path = log_path(file);
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = log_text(fs.read(&path).as_deref(), &name, at, lines);
    fs.write(&path, &text)
}
