//! Accounts and privileges in the app: the login dialog a protected file
//! shows when it opens, File › Manage › Security… (accounts and privilege
//! sets, saved with their digests by `fmp12::security::save`), and the
//! alert for actions the account's privileges refuse.
//!
//! Nothing here opens a file, or changes its security, without a login:
//! the file opens only with an account name and password that match, and
//! Manage Security asks again for a full access account before it writes.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use fmp12::security::{
    self, Account, FIELDS_ALL, FIELDS_LIMITED, FIELDS_NONE, Level, Menus, PrivilegeSet,
    RecordAccess, Security, TableAccess, flag,
};

use crate::chrome::{self, rgb};
use crate::{App, Database, i18n, wpf};

/// 🔸 Another file's account that must change its password.
const CHANGE_THERE: &str =
    "This account's password must be changed: open that file first to change it.";
/// The login dialog's check box (SEC-01 v1.7 §2.2), never ticked.
const SAVE_PASSWORD: &str = "Save password in credential manager";

/// UI strings: English keys, French as FileMaker 26's French UI writes them.
pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return key;
    }
    match key {
        "Manage" => "Gérer",
        "Security…" => "Sécurité…",
        "Manage Security" => "Gérer la sécurité",
        "Open" => "Ouvrir",
        "Sign In" => "Connexion",
        "Cancel" => "Annuler",
        "Account Name:" => "Nom de compte :",
        "Password:" => "Mot de passe :",
        "Sign in to open" => "Connectez-vous pour ouvrir",
        "Log In" => "Se connecter",
        SAVE_PASSWORD => "Enregistrer le mot de passe dans le gestionnaire d'identification",
        "This file is encrypted. Enter its encryption password." => {
            "Ce fichier est chiffré. Saisissez son mot de passe de chiffrement."
        }
        "Encryption password:" => "Mot de passe de chiffrement :",
        "Hint:" => "Indice :",
        "The encryption password is incorrect." => "Le mot de passe de chiffrement est incorrect.",
        "Save a Copy Without Encryption…" => "Enregistrer une copie non chiffrée…",
        "Save an Encrypted Copy…" => "Enregistrer une copie chiffrée…",
        "Encrypted Copy" => "Copie chiffrée",
        "Shared ID:" => "ID partagé :",
        "Confirm password:" => "Confirmer le mot de passe :",
        "Password hint:" => "Indice de mot de passe :",
        "Keep Open Storage" => "Conserver le stockage ouvert",
        "Save" => "Enregistrer",
        "The shared ID must have 1 to 32 characters." => {
            "L'ID partagé doit comporter de 1 à 32 caractères."
        }
        "Type an encryption password." => "Saisissez un mot de passe de chiffrement.",
        "The passwords do not match." => "Les mots de passe ne correspondent pas.",
        "Encryption passwords cannot be recovered." => {
            "Les mots de passe de chiffrement ne peuvent pas être récupérés."
        }
        CHANGE_THERE => {
            "Le mot de passe de ce compte doit être modifié : ouvrez d'abord ce fichier pour le faire."
        }
        "Container file not found:" => "Fichier de conteneur introuvable :",
        "Accounts" => "Comptes",
        "for" => "pour",
        "Authenticate via:" => "Authentifier via :",
        "FileMaker File or external server" => "Fichier FileMaker ou serveur externe",
        "FileMaker File supported. External server not supported on the current host" => {
            "Fichier FileMaker pris en charge. Serveur externe non pris en charge sur l'hôte actif"
        }
        "FileMaker File" => "Fichier FileMaker",
        "Priority" => "Priorité",
        "Type" => "Type",
        "Name" => "Nom",
        "Description" => "Description",
        "Help" => "Aide",
        "Advanced Settings..." => "Paramètres avancés...",
        "Close" => "Fermer",
        "Back" => "Retour",
        "Guest" => "Invité",
        "[Full Access]" => "[Accès intégral]",
        "[Data Entry Only]" => "[Saisie de données uniquement]",
        "[Read-Only Access]" => "[Accès en lecture seule]",
        "Privilege Sets" => "Jeux de privilèges",
        "New" => "Nouveau",
        "Duplicate" => "Dupliquer",
        "Delete" => "Supprimer",
        "Active" => "Actif",
        "Account" => "Compte",
        "Privilege Set" => "Jeu de privilèges",
        "Name:" => "Nom :",
        "Description:" => "Description :",
        "New password:" => "Nouveau mot de passe :",
        "(unchanged)" => "(inchangé)",
        "User must change password on next sign-in" => {
            "L'utilisateur doit modifier son mot de passe à la prochaine connexion"
        }
        "Records" => "Enregistrements",
        "Other tables" => "Autres tables",
        "Create" => "Créer",
        "View" => "Afficher",
        "Edit" => "Modifier",
        "Fields" => "Rubriques",
        "yes" => "oui",
        "no" => "non",
        "limited" => "limité",
        "Layouts" => "Modèles",
        "Scripts" => "Scripts",
        "Value Lists" => "Listes de valeurs",
        "All layouts" => "Tous les modèles",
        "Records via this layout" => "Enregistrements via ce modèle",
        "All scripts" => "Tous les scripts",
        "modifiable" => "modifiable",
        "view only" => "affichage seulement",
        "executable only" => "exécutable seulement",
        "no access" => "pas d'accès",
        "Extended Privileges" => "Privilèges étendus",
        "Other Privileges" => "Autres privilèges",
        "Allow printing" => "Autoriser l'impression",
        "Allow exporting" => "Autoriser l'exportation",
        "Manage extended privileges" => "Gérer les privilèges étendus",
        "Allow user to override data validation warnings" => {
            "Autoriser l'utilisateur à ignorer les avertissements de validation"
        }
        "Allow user to modify their own password" => {
            "Autoriser l'utilisateur à modifier son propre mot de passe"
        }
        "Minimum password length:" => "Longueur minimale du mot de passe :",
        "Available menu commands:" => "Commandes de menu disponibles :",
        "All" => "Toutes",
        "Editing only" => "Édition seulement",
        "Minimum" => "Minimum",
        "Calculation:" => "Calcul :",
        "Built-in privilege sets cannot be changed." => {
            "Les jeux de privilèges prédéfinis ne peuvent pas être modifiés."
        }
        "Confirm Full Access Login" => "Confirmer la connexion avec accès intégral",
        "Confirm new password:" => "Confirmation du mot de passe :",
        "Old password:" => "Ancien mot de passe :",
        "Change Password" => fmstore::accounts::CHANGE_TITLE,
        "Sign In as Guest" => fmstore::accounts::GUEST_BUTTON,
        "You must change the password of your FileMaker account before opening this file.  Enter your old password once and your new password twice." => {
            fmstore::accounts::CHANGE_TEXT
        }
        "The new password must be different from the old password." => {
            fmstore::accounts::SAME_PASSWORD
        }
        "The passwords in the “New password” and “Confirm password” fields do not match. Try again." => {
            fmstore::accounts::MISMATCH
        }
        "Enter a full access account name and password to save these changes." => {
            "Saisissez le nom et le mot de passe d'un compte à accès intégral pour enregistrer ces modifications."
        }
        "OK" => "OK",
        other => i18n::tr(other),
    }
}

/// French as the spec gives it, English otherwise.
fn l(fr: &'static str, en: &'static str) -> &'static str {
    if i18n::french() { fr } else { en }
}

/// FileMaker's alert for an account name and password that do not open
/// the file, also shown for an inactive account (French text as FileMaker
/// 26 shows it).
pub fn wrong_password() -> &'static str {
    if i18n::french() {
        "Le nom de compte et le mot de passe fournis ne permettent pas d'accéder à ce fichier."
    } else {
        security::LoginError::Invalid.message()
    }
}

/// "Your access privileges do not allow you to perform this action."
pub fn denied() -> &'static str {
    if i18n::french() {
        "Vos privilèges d'accès ne vous permettent pas d'effectuer cette action."
    } else {
        engine::DENIED_MESSAGE
    }
}

/// *Qualité* of a password (SEC-01 §3.4, §3.4a, display only, never
/// blocks): a rule with the spec's properties, exact formula 🔸.
/// Classes are lower, upper, digit, other; a "change" is two neighbouring
/// characters of different classes.
/// - one class only, or under 12 characters: *Faible*;
/// - fewer than 7 changes: *Faible* (changes, not length, decide);
/// - from 15 characters, 5·changes + 10·classes + 3·length ≥ 155: *Elevée*;
/// - otherwise *Modérée*.
///
/// No dictionary or repetition penalty. Matches every password §3.4 and
/// §3.4a list (the 72-character P08 is not given, so not checked).
pub fn quality(pw: &str) -> &'static str {
    let class = |c: char| match c {
        c if c.is_lowercase() => 0,
        c if c.is_uppercase() => 1,
        c if c.is_numeric() => 2,
        _ => 3,
    };
    let cs: Vec<u8> = pw.chars().map(class).collect();
    let len = cs.len();
    let changes = cs.windows(2).filter(|w| w[0] != w[1]).count();
    let classes = (0..4).filter(|k| cs.contains(k)).count();
    if classes < 2 || len < 12 || changes < 7 {
        "Faible"
    } else if len >= 15 && 5 * changes + 10 * classes + 3 * len >= 155 {
        "Elevée"
    } else {
        "Modérée"
    }
}

/// *Modifier mot de passe*'s dialog in a script (SEC-01 v1.5 L29): the
/// text, *Nom de compte* (read-only), the three masked password fields
/// pre-filled by the step (`inputs`: old, new, confirmation), *Qualité*
/// of the new one, OK / *Annuler*. v1.6 L30: OK with a confirmation that
/// differs gives the mismatch alert (`Err`, « …“Retapez le nouveau mot de
/// passe”… ») and keeps the dialog with its contents; a wrong old password
/// (212) or new = old (209) closes it with no alert, the step's error.
pub(crate) fn change_password_step_ui(
    ctx: &egui::Context,
    d: &script::Dialog,
    inputs: &mut Vec<String>,
) -> Option<Result<script::Answer, String>> {
    use fmstore::accounts::CHANGE_LABELS as L;
    inputs.resize(3, String::new());
    let mut button = None;
    egui::Modal::new(egui::Id::NULL.with("script_change_password")).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.heading(&d.title);
        ui.label(&d.message);
        egui::Grid::new("step_change_grid")
            .num_columns(2)
            .show(ui, |ui| {
                let lab = ui.label(L[0]);
                ui.label(d.account.as_deref().unwrap_or_default())
                    .labelled_by(lab.id);
                ui.end_row();
                for (i, label) in [(0, L[1]), (1, L[2]), (2, L[4])] {
                    let lab = ui.label(label);
                    ui.add(
                        egui::TextEdit::singleline(&mut inputs[i])
                            .password(true)
                            .id_salt(("step_change", i)),
                    )
                    .labelled_by(lab.id);
                    ui.end_row();
                    if i == 1 {
                        let lab = ui.label(L[3]);
                        ui.label(quality(&inputs[1])).labelled_by(lab.id);
                        ui.end_row();
                    }
                }
            });
        ui.horizontal(|ui| {
            for (i, b) in d.buttons.iter().enumerate() {
                if ui.button(b).clicked() {
                    button = Some(i + 1);
                }
            }
        });
    });
    let button = button?;
    if button == 1 && inputs[1] != inputs[2] {
        return Some(Err(fmstore::accounts::MISMATCH.into()));
    }
    Some(Ok(script::Answer::Dialog(script::DialogAnswer {
        button,
        inputs: inputs.clone(),
    })))
}

/// The operating system's user name (`USERNAME`, `USER` elsewhere), which
/// the login dialog proposes (SEC-01 v1.7 §2.2); empty when unset.
pub(crate) fn os_user_name() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default()
}

/// A protected file waiting for its login dialog (SEC-01 §2.3).
pub struct Login {
    pub name: String,
    pub file: fmp12::File,
    pub path: Option<std::path::PathBuf>,
    pub account: String,
    pub password: String,
    /// Failed logins of this opening: the 4th abandons it.
    pub attempts: u32,
    /// `[Guest]` is active: the dialog has the guest button.
    pub guest: bool,
    /// The account must change its password: « Modifier mot de passe ».
    pub change: Option<Change>,
    pub error: Option<String>,
    /// The file is that of this data source of the open file
    /// (`external_ui.rs`), not one to show.
    pub source: Option<u32>,
}

/// The forced password change dialog (SEC-01 §2.4).
#[derive(Default)]
pub struct Change {
    pub old: String,
    pub new: String,
    pub confirm: String,
    pub error: Option<String>,
}

/// The Manage Security dialog: a working copy of the file's security.
pub struct Manage {
    sec: Security,
    /// Advanced Settings (the privilege sets) open over the list.
    advanced: bool,
    account: Option<u32>,
    set: Option<u32>,
    /// New password typed for an account (account id → text).
    passwords: std::collections::BTreeMap<u32, String>,
    /// « limité… » calculations of record rights being typed: (set, table,
    /// action) → text; compiled and stored with the set on OK.
    limits: BTreeMap<(u32, u32, usize), String>,
    /// *Privilèges personnalisés d'accès aux enregistrements* (SEC-02 §2.5).
    custom: Option<CustomRecords>,
    /// *Modifier le privilège étendu* (SEC-02 §2.6): keyword, description,
    /// the sets checked.
    extended: Option<(String, String, BTreeSet<u32>)>,
    /// The S23 alert is up / was answered *Autoriser*.
    no_password_alert: bool,
    no_password_allowed: bool,
    /// The full access login asked for on OK.
    confirm: Option<(String, String)>,
    error: Option<String>,
}

/// One row of the custom record privileges: a table (`None`: [Toute
/// nouvelle table]), its name, its rights (`None`: `-`, no entry) and its
/// per-field list.
#[derive(Clone)]
struct RecordRow {
    table: Option<u32>,
    name: String,
    access: Option<RecordAccess>,
    fields: BTreeMap<u32, u8>,
    limits: [Option<security::Limit>; 4],
}

/// The field list's rows: field id, name, access.
type FieldRows = Vec<(u32, String, u8)>;

/// *Privilèges personnalisés d'accès aux enregistrements* of set `set`.
struct CustomRecords {
    set: u32,
    rows: Vec<RecordRow>,
    selected: BTreeSet<usize>,
    /// The *Calcul* dialog of a « limité… » right: action (0 create, 1
    /// view, 2 edit, 3 delete), text, occurrence, function search, find.
    calc: Option<(usize, String, u32, String, String)>,
    /// *Privilèges personnalisés d'accès aux rubriques*: row, fields
    /// (id, name, access), the selected ones.
    fields: Option<(usize, FieldRows, BTreeSet<usize>)>,
}

/// An encrypted file waiting for its encryption password (never stored
/// or logged; cleared once tried).
pub struct EarPrompt {
    pub name: String,
    pub bytes: Vec<u8>,
    pub path: Option<std::path::PathBuf>,
    pub hint: Option<String>,
    pub password: String,
    pub error: Option<String>,
}

/// Save an Encrypted Copy: the options of FileMaker's Developer
/// Utilities "Enable Database Encryption" (shared ID, encryption password
/// and hint, Keep Open Storage). The password is never stored or logged.
#[derive(Default)]
pub struct EncryptCopy {
    pub shared_id: String,
    pub password: String,
    pub confirm: String,
    pub hint: String,
    pub keep_open: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct State {
    pub login: Option<Login>,
    pub ear: Option<EarPrompt>,
    pub encrypt: Option<EncryptCopy>,
    manage: Option<Manage>,
    /// File › *Modifier mot de passe…*: old, new, confirmation.
    pub change: Option<Vec<String>>,
}

/// The [`fmp12::ear::Encryption`] of the encrypted copy dialog, or why not.
/// Claris: the shared ID has 1 to 32 characters.
pub(crate) fn encrypt_options(p: &EncryptCopy) -> Result<fmp12::ear::Encryption, String> {
    let n = p.shared_id.chars().count();
    if !(1..=32).contains(&n) {
        return Err(t("The shared ID must have 1 to 32 characters.").into());
    }
    if p.password.is_empty() {
        return Err(t("Type an encryption password.").into());
    }
    if p.password != p.confirm {
        return Err(t("The passwords do not match.").into());
    }
    fmp12::new_encryption(&p.password, &p.hint, &p.shared_id).map_err(|e| e.to_string())
}

fn access_label(v: u8, script: bool) -> &'static str {
    match v {
        security::MODIFIABLE => t("modifiable"),
        security::VIEW_ONLY if script => t("executable only"),
        security::VIEW_ONLY => t("view only"),
        _ => t("no access"),
    }
}

/// A combo box over modifiable / view only (executable) / no access.
fn access_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    v: &mut u8,
    script: bool,
) -> bool {
    let before = *v;
    egui::ComboBox::from_id_salt(id)
        .selected_text(access_label(*v, script))
        .show_ui(ui, |ui| {
            for x in [
                security::MODIFIABLE,
                security::VIEW_ONLY,
                security::NO_ACCESS,
            ] {
                ui.selectable_value(v, x, access_label(x, script));
            }
        });
    *v != before
}

impl App {
    /// Opens a file that needs a login: keeps it for the login dialog.
    pub(crate) fn ask_login(&mut self, name: String, file: fmp12::File) {
        let guest = Security::load(&file)
            .ok()
            .and_then(|s| s.account(fmstore::accounts::GUEST).map(|g| g.active))
            .unwrap_or(false);
        self.security.login = Some(Login {
            name,
            file,
            path: None,
            // SEC-01 v1.7 §2.2: the operating system's user name.
            account: os_user_name(),
            password: String::new(),
            attempts: 0,
            guest,
            change: None,
            error: None,
            source: None,
        });
    }

    /// Opens an encrypted file: keeps it for the encryption password dialog.
    pub(crate) fn ask_encryption_password(&mut self, name: String, bytes: Vec<u8>) {
        self.security.ear = Some(EarPrompt {
            hint: fmp12::ear::hint(&bytes),
            name,
            bytes,
            path: None,
            password: String::new(),
            error: None,
        });
    }

    /// The encryption password dialog FileMaker shows for a file with
    /// encryption at rest; the right password decrypts it in memory.
    fn ear_ui(&mut self, ctx: &egui::Context) {
        let Some(p) = self.security.ear.as_mut() else {
            return;
        };
        let (mut submit, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::NULL.with("ear")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(format!("{} « {} »", t("Open"), p.name));
            ui.label(t("This file is encrypted. Enter its encryption password."));
            ui.horizontal(|ui| {
                let lab = ui.label(t("Encryption password:"));
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut p.password)
                            .password(true)
                            .id_salt("ear_password"),
                    )
                    .labelled_by(lab.id);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
            });
            if let Some(h) = &p.hint {
                ui.label(format!("{} {h}", t("Hint:")));
            }
            if let Some(e) = &p.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                cancel = ui.button(t("Cancel")).clicked();
                submit |= ui.button(t("Open")).clicked();
            });
        });
        if cancel {
            self.security.ear = None;
            return;
        }
        if !submit {
            return;
        }
        let pw = std::mem::take(&mut p.password);
        match fmp12::File::from_encrypted_bytes(p.bytes.clone(), &pw) {
            Ok(file) => {
                let Some(p) = self.security.ear.take() else {
                    return;
                };
                self.open_file(p.name, file);
                if let Some(d) = self.doc.as_mut() {
                    d.path = p.path.clone();
                }
                if let Some(l) = self.security.login.as_mut() {
                    l.path = p.path;
                }
            }
            Err(fmp12::Error::EncryptionPassword) => {
                p.error = Some(t("The encryption password is incorrect.").to_string());
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.security.ear = None;
            }
        }
    }

    /// File › Save an Encrypted Copy…: asks for the encryption options.
    pub(crate) fn open_encrypt_copy(&mut self) {
        self.security.encrypt = Some(EncryptCopy::default());
    }

    fn encrypt_copy_ui(&mut self, ctx: &egui::Context) {
        let Some(p) = self.security.encrypt.as_mut() else {
            return;
        };
        let (mut submit, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::NULL.with("encrypt_copy")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading(t("Encrypted Copy"));
            egui::Grid::new("encrypt_copy_grid")
                .num_columns(2)
                .show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, label, text: &mut String, secret| {
                        let lab = ui.label(t(label));
                        ui.add(egui::TextEdit::singleline(text).password(secret))
                            .labelled_by(lab.id);
                        ui.end_row();
                    };
                    row(ui, "Shared ID:", &mut p.shared_id, false);
                    row(ui, "Encryption password:", &mut p.password, true);
                    row(ui, "Confirm password:", &mut p.confirm, true);
                    row(ui, "Password hint:", &mut p.hint, false);
                });
            ui.checkbox(&mut p.keep_open, t("Keep Open Storage"));
            ui.label(t("Encryption passwords cannot be recovered."));
            if let Some(e) = &p.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                cancel = ui.button(t("Cancel")).clicked();
                submit = ui.button(t("Save")).clicked();
            });
        });
        if cancel {
            self.security.encrypt = None;
            return;
        }
        if !submit {
            return;
        }
        match encrypt_options(p) {
            Ok(enc) => {
                let keep_open = p.keep_open;
                self.security.encrypt = None;
                self.save_copy_encrypted(ctx, Some(enc), keep_open, None);
            }
            Err(e) => p.error = Some(e),
        }
    }

    /// Shows the file the login dialog opened, from its path.
    fn opened_from_login(&mut self, db: Database) {
        let Some(l) = self.security.login.take() else {
            return;
        };
        if let Some(source) = l.source {
            return self.external_opened(source, l.path.as_deref(), db, l.file);
        }
        self.opened(l.name, db, l.file);
        self.external.login = l.change.is_none().then_some((l.account, l.password));
        if let Some(d) = self.doc.as_mut() {
            // SEC-01 v1.2 L20: account steps give 6 on a read-only file.
            d.db.access.read_only = l
                .path
                .as_deref()
                .and_then(|p| std::fs::metadata(p).ok())
                .is_some_and(|m| m.permissions().readonly());
            d.path = l.path;
        }
    }

    /// The login dialog is given up: another file's tables stay without
    /// data (212, SEC-01 §2.3).
    fn login_abandoned(&mut self) {
        if let Some((source, name)) = self
            .security
            .login
            .take()
            .and_then(|l| Some((l.source?, l.name)))
        {
            self.external_failed(source, engine::NO_ACCOUNT, &name);
        }
    }

    /// One failed attempt of this opening (SEC-01 v1.2 §2.3: wrong name or
    /// password, inactive account, wrong old password in the change
    /// dialog): the alert, or after the 4th the opening ends with none.
    fn login_failed(&mut self) {
        let Some(l) = self.security.login.as_mut() else {
            return;
        };
        l.attempts += 1;
        l.change = None;
        l.password.clear();
        if l.attempts >= fmstore::accounts::MAX_ATTEMPTS {
            self.login_abandoned();
        } else {
            l.error = Some(wrong_password().to_string());
        }
    }

    /// The login dialog ("Open <file>", SEC-01 §2.3): account name and
    /// password checked by `fmstore::accounts` (names ignoring case, not
    /// trimmed; passwords exact), the guest button while `[Guest]` is
    /// active, 4 failed attempts then the opening is abandoned.
    fn login_ui(&mut self, ctx: &egui::Context) {
        if self
            .security
            .login
            .as_ref()
            .is_some_and(|l| l.change.is_some())
        {
            return self.change_password_ui(ctx);
        }
        let Some(l) = self.security.login.as_mut() else {
            return;
        };
        let (mut submit, mut cancel, mut guest) = (false, false, false);
        egui::Modal::new(egui::Id::NULL.with("login")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            // SEC-01 v1.7 §2.2–2.3: « Ouvrir "<file>" ».
            ui.heading(format!("{} \"{}\"", t("Open"), l.name));
            ui.label(format!("{} \"{}\".", t("Sign in to open"), l.name));
            egui::Grid::new("login_grid").num_columns(2).show(ui, |ui| {
                let lab = ui.label(t("Account Name:"));
                ui.add(egui::TextEdit::singleline(&mut l.account).id_salt("login_account"))
                    .labelled_by(lab.id);
                ui.end_row();
                let lab = ui.label(t("Password:"));
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut l.password)
                            .password(true)
                            .id_salt("login_password"),
                    )
                    .labelled_by(lab.id);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                ui.end_row();
            });
            // ponytail: shown off and inert; BaseCraft stores no password
            // (the credential manager writes outside the file, SEC-01 §1).
            let mut keep = false;
            ui.add_enabled(false, egui::Checkbox::new(&mut keep, t(SAVE_PASSWORD)));
            if let Some(e) = &l.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                if l.guest && ui.button(t("Sign In as Guest")).clicked() {
                    guest = true;
                }
                if ui.button(t("Log In")).clicked() {
                    submit = true;
                }
                if ui.button(t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if cancel {
            return self.login_abandoned();
        }
        let r = if guest {
            Database::load_as_guest(&l.file)
        } else if submit {
            Database::load_as(&l.file, &l.account, &l.password)
        } else {
            return;
        };
        match r {
            Ok(db) => self.opened_from_login(db),
            // Another file is only read: its password is changed there.
            Err(fmp12::Error::Login(security::LoginError::MustChange)) if l.source.is_some() => {
                l.password.clear();
                l.error = Some(t(CHANGE_THERE).to_string());
            }
            // A correct login whose account must change its password.
            Err(fmp12::Error::Login(security::LoginError::MustChange)) => {
                l.password.clear();
                l.error = None;
                l.change = Some(Change::default());
            }
            // Wrong name or password, or an inactive account: one alert;
            // after the 4th failure the dialog does not come back.
            Err(fmp12::Error::Login(_)) => self.login_failed(),
            Err(fmp12::Error::Security(e)) => l.error = Some(e),
            Err(e) => {
                self.error = Some(e.to_string());
                self.login_abandoned();
            }
        }
    }

    /// « Modifier mot de passe » (SEC-01 §2.4): a wrong old password, or a
    /// new one equal to it, goes back to the login dialog with its alert,
    /// the wrong old password counted as a failed attempt (v1.2); *Annuler*
    /// goes back without counting; a confirmation that differs keeps the
    /// dialog; a valid change opens the file with the new password, saved
    /// with it.
    fn change_password_ui(&mut self, ctx: &egui::Context) {
        let Some(l) = self.security.login.as_mut() else {
            return;
        };
        let Some(c) = l.change.as_mut() else { return };
        let (mut ok, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::NULL.with("change_password")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading(t("Change Password"));
            ui.label(t("You must change the password of your FileMaker account before opening this file.  Enter your old password once and your new password twice."));
            egui::Grid::new("change_grid").num_columns(2).show(ui, |ui| {
                let lab = ui.label(t("Account Name:"));
                ui.label(&l.account).labelled_by(lab.id);
                ui.end_row();
                for (label, v, id) in [
                    ("Old password:", &mut c.old, "change_old"),
                    ("New password:", &mut c.new, "change_new"),
                    ("Confirm new password:", &mut c.confirm, "change_confirm"),
                ] {
                    let lab = ui.label(t(label));
                    ui.add(egui::TextEdit::singleline(v).password(true).id_salt(id))
                        .labelled_by(lab.id);
                    ui.end_row();
                }
            });
            if let Some(e) = &c.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                ok = ui.button(t("OK")).clicked();
                cancel = ui.button(t("Cancel")).clicked();
            });
        });
        if cancel {
            l.change = None;
            return;
        }
        if !ok {
            return;
        }
        let account = Security::load(&l.file)
            .ok()
            .and_then(|s| s.account_named(&l.account).map(Account::to_store))
            .unwrap_or_default();
        let nfd = security::nfd;
        let r =
            fmstore::accounts::check_change(&account, &nfd(&c.old), &nfd(&c.new), &nfd(&c.confirm));
        use fmstore::accounts::ChangeRefusal;
        let message = |r: ChangeRefusal| match r {
            ChangeRefusal::WrongOld => wrong_password(),
            ChangeRefusal::Same => t("The new password must be different from the old password."),
            ChangeRefusal::Mismatch => t(
                "The passwords in the “New password” and “Confirm password” fields do not match. Try again.",
            ),
        };
        let opened = match r {
            Err(ChangeRefusal::WrongOld) => return self.login_failed(),
            Err(r) if r.back_to_login() => {
                l.error = Some(message(r).to_string());
                l.change = None;
                return;
            }
            Err(r) => {
                c.error = Some(message(r).to_string());
                return;
            }
            // The new password is written by fmp12's account writer.
            Ok(()) => Database::load_changing_password(&l.file, &l.account, &c.old, &c.new),
        };
        match opened {
            Ok(db) => self.opened_from_login(db),
            Err(e) => c.error = Some(e.to_string()),
        }
    }

    /// File › *Modifier mot de passe…* (SEC-01 v1.7 §2.2).
    pub(crate) fn open_change_password(&mut self) {
        self.security.change = Some(vec![String::new(); 3]);
    }

    /// The dialog of the step *Modifier mot de passe* with dialog
    /// ([`change_password_step_ui`]) for the current account, with the same
    /// rules (SEC-01 v1.7: its alerts were observed for the step only 🔸):
    /// a differing confirmation alerts and keeps the dialog; a wrong old
    /// password or new = old closes it with no alert and nothing changed.
    fn file_change_password_ui(&mut self, ctx: &egui::Context) {
        let Some(inputs) = self.security.change.as_mut() else {
            return;
        };
        let Some(d) = self.doc.as_mut() else {
            self.security.change = None;
            return;
        };
        use fmstore::accounts::{CHANGE_STEP_TEXT, CHANGE_TITLE};
        let dialog = script::Dialog {
            title: CHANGE_TITLE.into(),
            message: CHANGE_STEP_TEXT.into(),
            buttons: vec!["OK".into(), t("Cancel").into()],
            inputs: Vec::new(),
            password: vec![true; 3],
            account: Some(
                d.db.session()
                    .map(|s| s.account_name().to_string())
                    .unwrap_or_default(),
            ),
        };
        match change_password_step_ui(ctx, &dialog, inputs) {
            None => {}
            Some(Err(e)) => self.messages.push((String::new(), e)),
            Some(Ok(a)) => {
                self.security.change = None;
                if let script::Answer::Dialog(a) = a
                    && a.button == 1
                    && d.db.change_password(&a.inputs[0], &a.inputs[1]).is_ok()
                {
                    self.dirty = true;
                }
            }
        }
    }

    /// File › Manage › Security…: only for a full access account.
    pub(crate) fn open_security(&mut self) {
        if self.remote_refuses(t("Manage Security")) {
            return;
        }
        let Some(d) = self.doc.as_ref() else { return };
        if !d.db.full_access() {
            self.messages.push((String::new(), denied().to_string()));
            return;
        }
        match Security::load(&d.file) {
            Ok(sec) => {
                self.security.manage = Some(Manage {
                    account: None,
                    set: sec.sets.first().map(|s| s.id),
                    sec,
                    advanced: false,
                    passwords: Default::default(),
                    limits: Default::default(),
                    custom: None,
                    extended: None,
                    no_password_alert: false,
                    no_password_allowed: false,
                    confirm: None,
                    error: None,
                })
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// The alert of an action the privileges refuse.
    pub(crate) fn deny(&mut self) {
        self.messages.push((String::new(), denied().to_string()));
    }

    /// Whether the account may modify layout `i` (SEC-02 §2.1: the sets
    /// other than [Full Access] only view layouts).
    pub(crate) fn may_edit_layout(&self, i: usize) -> bool {
        self.doc.as_ref().is_some_and(|d| {
            d.layouts
                .get(i)
                .is_none_or(|l| d.db.layout_access(l.id) == security::MODIFIABLE)
        })
    }

    /// Whether the account may modify every script, new ones too (id 0:
    /// the set's choice for all scripts): the workspace saves them all.
    pub(crate) fn may_edit_scripts(&self) -> bool {
        let modifiable =
            |id| (self.doc.as_ref()).is_none_or(|d| d.db.script_access(id) == security::MODIFIABLE);
        self.engine
            .as_ref()
            .is_some_and(|e| modifiable(0) && e.scripts.iter().all(|s| modifiable(s.id)))
    }

    /// The login dialog, Manage Security, and the alert for an action the
    /// privileges refused (once per refusal).
    pub(crate) fn security_dialogs(&mut self, ctx: &egui::Context) {
        self.ear_ui(ctx);
        self.encrypt_copy_ui(ctx);
        self.login_ui(ctx);
        self.file_change_password_ui(ctx);
        if let Some(d) = self.doc.as_mut()
            && d.db.last_denied().is_some()
        {
            self.deny();
        }
        self.manage_ui(ctx);
    }

    fn manage_ui(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.security.manage.take() else {
            return;
        };
        let Some(d) = self.doc.as_ref() else { return };
        let names = fmp12::calc::FileNames::load(&d.file).unwrap_or_default();
        let mut close = None;
        let title = format!("{} {} “{}”", t("Manage Security"), t("for"), d.name);
        // VIS-36: a 844 × 461 px client area; the account list, its detail
        // panel at the right while an account is selected.
        let shut = wpf::dialog(ctx, "manage_security", &title, [844.0, 461.0], |ui| {
            use wpf::{INK, at};
            let o = wpf::origin(ui);
            let s = t("Authenticate via:");
            let r = at(o, [11.0, 37.0, 128.0, 23.0]);
            let resp = ui.interact(
                r,
                ui.scope_id().with("sec_auth_title"),
                egui::Sense::hover(),
            );
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, s));
            crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 16.0);
            let (fam, ..) = crate::fonts::family(Some("Segoe UI"), true, false);
            let font = egui::FontId::new(16.0, fam);
            let at_ = r.left_center() + egui::vec2(0.0, -1.0);
            ui.painter()
                .text(at_, egui::Align2::LEFT_CENTER, s, font, INK);
            let via = t("FileMaker File or external server");
            let r = at(o, [149.0, 39.0, 220.0, 21.0]);
            wpf::combo(ui, r, "sec_auth", via, true, &[((), via, true)]);
            let note =
                t("FileMaker File supported. External server not supported on the current host");
            wpf::text_in(ui, at(o, [384.0, 42.0, 451.0, 15.0]), note, note, INK);
            accounts_list(ui, o, &mut m);
            if let Some(id) = m.account {
                let r = at(o, [545.0, 70.0, 290.0, 379.0]);
                wpf::list_box(ui, r, rgb(0xB4B4B4));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)));
                account_panel(&mut child, &mut m, id);
            }
            let help = at(o, [11.0, 459.0, 20.0, 23.0]);
            // ponytail: no help pages in BaseCraft; the ? is greyed.
            let name = format!("{} ?", t("Help"));
            ui.interact(help, ui.scope_id().with("sec_help"), egui::Sense::hover())
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, &name));
            let ink = rgb(0x666866);
            let c = help.center();
            ui.painter()
                .circle_stroke(c, 8.0, egui::Stroke::new(1.0, ink));
            let font = chrome::font(wpf::PX);
            ui.painter()
                .text(c, egui::Align2::CENTER_CENTER, "?", font, ink);
            let adv = t("Advanced Settings...");
            if wpf::button(ui, at(o, [37.0, 459.0, 151.0, 23.0]), adv, true, false).clicked() {
                m.advanced = true;
            }
            caption(ui, at(o, [56.0, 463.0, 113.0, 15.0]), adv);
            if let Some(e) = &m.error {
                let r = at(o, [200.0, 463.0, 460.0, 15.0]);
                wpf::text_in(ui, r, e, e, egui::Color32::RED);
            }
            if wpf::button(ui, at(o, [674.0, 459.0, 75.0, 23.0]), "OK", true, true).clicked() {
                close = Some(true);
            }
            let r = at(o, [755.0, 459.0, 80.0, 23.0]);
            if wpf::button(ui, r, t("Cancel"), true, false).clicked() {
                close = Some(false);
            }
            let ctx = ui.ctx().clone();
            if m.advanced {
                egui::Modal::new(egui::Id::NULL.with("security_advanced")).show(&ctx, |ui| {
                    ui.set_min_width(760.0);
                    ui.heading(t("Privilege Sets"));
                    sets_tab(ui, &mut m, d);
                    extended_tab(ui, &mut m);
                    if ui.button(t("Close")).clicked() {
                        m.advanced = false;
                    }
                });
                custom_records_ui(&ctx, &mut m, d);
                extended_editor_ui(&ctx, &mut m);
            }
            if m.no_password_alert {
                egui::Modal::new(egui::Id::NULL.with("security_no_password")).show(&ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(no_password_alert());
                    ui.horizontal(|ui| {
                        if ui.button(l("Autoriser", "Allow")).clicked() {
                            m.no_password_alert = false;
                            m.no_password_allowed = true;
                            close = Some(true);
                        }
                        if ui.button(t("Cancel")).clicked() {
                            m.no_password_alert = false;
                        }
                    });
                });
            }
            if let Some((mut acc, mut pw)) = m.confirm.take() {
                let mut keep = true;
                egui::Modal::new(egui::Id::NULL.with("security_confirm")).show(&ctx, |ui| {
                    ui.strong(t("Confirm Full Access Login"));
                    ui.label(t(
                        "Enter a full access account name and password to save these changes.",
                    ));
                    egui::Grid::new("confirm_grid")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(t("Account Name:"));
                            ui.add(egui::TextEdit::singleline(&mut acc).id_salt("confirm_account"));
                            ui.end_row();
                            ui.label(t("Password:"));
                            ui.add(
                                egui::TextEdit::singleline(&mut pw)
                                    .password(true)
                                    .id_salt("confirm_password"),
                            );
                            ui.end_row();
                        });
                    if let Some(e) = &m.error {
                        ui.colored_label(egui::Color32::RED, e);
                    }
                    ui.horizontal(|ui| {
                        if ui.button(t("Sign In")).clicked() {
                            close = Some(true);
                        }
                        if ui.button(t("Back")).clicked() {
                            keep = false;
                        }
                    });
                });
                if keep {
                    m.confirm = Some((acc, pw));
                }
            }
        });
        if shut {
            close = Some(false);
        }
        match close {
            None => self.security.manage = Some(m),
            Some(false) => {}
            Some(true) => {
                if let Err(e) = self.apply_security(&mut m, &names) {
                    m.error = (!e.is_empty()).then_some(e);
                    self.security.manage = Some(m);
                }
            }
        }
    }

    /// OK in Manage Security: asks for a full access login (the first OK
    /// shows the fields), then writes the accounts and privilege sets.
    fn apply_security(
        &mut self,
        m: &mut Manage,
        names: &fmp12::calc::FileNames,
    ) -> Result<(), String> {
        // SEC-02 S23 / SEC-01 §2.1: a full access account without a
        // password asks first.
        if !m.no_password_allowed && no_password_full_access(m) {
            m.no_password_alert = true;
            return Err(String::new());
        }
        let Some((acc, pw)) = m.confirm.clone() else {
            m.confirm = Some((
                self.doc
                    .as_ref()
                    .and_then(|d| d.db.session())
                    .map(|s| s.account_name().to_string())
                    .unwrap_or_default(),
                String::new(),
            ));
            // No message: the dialog stays open on the login fields.
            return Err(String::new());
        };
        let Some(d) = self.doc.as_mut() else {
            return Ok(());
        };
        let old = Security::load(&d.file).map_err(|e| e.to_string())?;
        let session = old.login(&acc, &pw).map_err(|e| match e {
            security::LoginError::Invalid => wrong_password().to_string(),
            e => e.to_string(),
        })?;
        if !session.full_access() {
            return Err(denied().to_string());
        }
        let mut new = m.sec.clone();
        for (id, p) in &m.passwords {
            if let Some(a) = new.accounts.iter_mut().find(|a| a.id == *id)
                && !p.is_empty()
            {
                a.set_password(p);
            }
        }
        for ((set, table, action), src) in &m.limits {
            let to = names
                .occurrences
                .iter()
                .find(|o| o.base_table == *table)
                .map_or(0, |o| o.id);
            let l = security::limit(src, to, names).map_err(|e| format!("{src}: {e}"))?;
            if let Some(ta) = new
                .sets
                .iter_mut()
                .find(|s| s.id == *set)
                .and_then(|s| s.tables.get_mut(table))
            {
                ta.limits[*action] = Some(l);
            }
        }
        let bytes = security::save(&d.file, &session, &new).map_err(|e| e.to_string())?;
        let file = d.file.replaced(bytes).map_err(|e| e.to_string())?;
        d.db.refresh_security(&file).map_err(|e| e.to_string())?;
        d.file = file;
        self.dirty = true;
        Ok(())
    }
}

/// A name as FileMaker shows it: the built-in accounts and sets in the
/// interface's language.
fn shown(s: &str) -> String {
    let s = s.replace('\u{e002}', t("Guest"));
    // The built-in names as the file stores them, in English or (a file
    // made by FileMaker French, Create › Blank's) in French.
    match s.as_str() {
        "[Guest]" | "[Invité]" => format!("[{}]", t("Guest")),
        "[Full Access]" | "[Accès intégral]" => t("[Full Access]").into(),
        "[Data Entry Only]" | "[Saisie de données uniquement]" => t("[Data Entry Only]").into(),
        "[Read-Only Access]" | "[Accès en lecture seule]" => t("[Read-Only Access]").into(),
        _ => s,
    }
}

/// A caption's own text box over `r` (drawn by its button), named `s`.
fn caption(ui: &egui::Ui, r: egui::Rect, s: &str) {
    let id = ui.scope_id().with(("sec_caption", s));
    ui.interact(r, id, egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, s));
}

/// The accounts as FileMaker lists them (VIS-36): priority, active, type,
/// name (bold), privilege set (a drop-down on the row; [Full Access] in
/// red) and description, 24 px rows; + New and − under the list.
fn accounts_list(ui: &mut egui::Ui, o: egui::Pos2, m: &mut Manage) {
    use wpf::{INK, at};
    let width = if m.account.is_some() { 524.0 } else { 824.0 };
    let frame = at(o, [11.0, 70.0, width, 379.0]);
    wpf::list_box(ui, frame, rgb(0xB4B4B4));
    let clip = ui.clip_rect().intersect(frame.shrink(1.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(frame));
    ui.set_clip_rect(clip);
    chrome::region(&ui, at(o, [14.0, 71.0, 818.0, 20.0]), "en-tête de colonnes");
    for (x, w, title) in [
        (14.0, 42.0, t("Priority")),
        (56.0, 29.0, t("Active")),
        (85.0, 101.0, t("Type")),
        (186.0, 109.0, t("Name")),
        (295.0, 165.0, t("Privilege Set")),
        (460.0, 300.0, t("Description")),
    ] {
        wpf::header_cell(&ui, at(o, [x, 71.0, w, 20.0]), &format!("colonne {title}"));
        wpf::text_in(
            &ui,
            at(o, [x + 2.0, 73.0, w - 4.0, 15.0]),
            title,
            title,
            INK,
        );
    }
    let sets: Vec<(u32, String, bool)> = m
        .sec
        .sets
        .iter()
        .map(|s| (s.id, shown(&s.name), s.full_access()))
        .collect();
    let mut y = 91.0;
    for (i, a) in m.sec.accounts.iter_mut().enumerate() {
        let row = at(o, [12.0, y, 822.0, 24.0]);
        if m.account == Some(a.id) {
            ui.painter().rect_filled(row, 0.0, rgb(0xCCE8FF));
        }
        let mut hits = vec![wpf::row(&ui, row, ("sec_row", a.id))];
        let n = (i + 1).to_string();
        hits.push(wpf::text(&ui, o, 18.0, y + 5.0, &n, INK));
        let r = at(o, [60.0, y + 4.0, 16.0, 16.0]);
        wpf::check_bare(&ui, r, t("Active"), &mut a.active, true);
        hits.push(wpf::text(&ui, o, 89.0, y + 5.0, t("FileMaker File"), INK));
        let nm = shown(&a.name);
        let w = wpf::styled_width(&ui, &nm, [true, false]);
        let r = at(o, [190.0, y + 5.0, w.min(100.0), 15.0]);
        hits.push(wpf::styled(&ui, r, &nm, INK, [true, false]));
        // The set: a drop-down look, its border while hovered.
        let (set, full) = sets
            .iter()
            .find(|s| s.0 == a.privilege_set)
            .map_or((String::new(), false), |s| (s.1.clone(), s.2));
        let r = at(o, [299.0, y + 1.0, 153.0, 22.0]);
        let resp = ui.interact(
            r,
            ui.scope_id().with(("sec_set", a.id)),
            egui::Sense::click(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &set));
        let p = ui.painter();
        if resp.hovered() {
            p.rect_stroke(
                r,
                0.0,
                egui::Stroke::new(1.0, rgb(0x7EB4EA)),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if full { egui::Color32::RED } else { INK };
        let font = chrome::font(wpf::PX);
        p.text(
            r.left_center() + egui::vec2(4.0, -1.0),
            egui::Align2::LEFT_CENTER,
            &set,
            font,
            ink,
        );
        if resp.hovered() {
            let c = egui::pos2(r.right() - 10.0, r.center().y);
            let s = egui::Stroke::new(1.0, rgb(0x606060));
            p.line_segment([c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, 2.0)], s);
            p.line_segment([c + egui::vec2(0.0, 2.0), c + egui::vec2(4.0, -2.0)], s);
        }
        egui::Popup::menu(&resp).show(|ui| {
            for (sid, n, _) in &sets {
                if ui.selectable_label(a.privilege_set == *sid, n).clicked() {
                    a.privilege_set = *sid;
                }
            }
        });
        let r = at(o, [462.0, y + 5.0, 0.0, 15.0]);
        hits.push(wpf::cell(&ui, r, 290.0, &a.description, INK));
        if hits.iter().any(egui::Response::clicked) {
            m.account = if m.account == Some(a.id) {
                None
            } else {
                Some(a.id)
            };
        }
        y += 24.0;
    }
    // + New, duplicate (greyed: BaseCraft copies no account), − Delete.
    let bar = [rgb(0xDDDDDD), rgb(0xB4B4B4)];
    let strip = at(o, [12.0, 430.0, width - 2.0, 18.0]);
    ui.painter().rect_filled(strip, 0.0, bar[0]);
    ui.painter().hline(
        strip.x_range(),
        strip.top() + 0.5,
        egui::Stroke::new(1.0, bar[1]),
    );
    let new = wpf::tool_button(
        &ui,
        at(o, [11.0, 430.0, 77.0, 19.0]),
        t("New"),
        true,
        bar,
        |p, r, ink| {
            let c = r.left_center() + egui::vec2(11.0, 0.0);
            let s = egui::Stroke::new(1.5, ink);
            p.line_segment([c - egui::vec2(4.0, 0.0), c + egui::vec2(4.0, 0.0)], s);
            p.line_segment([c - egui::vec2(0.0, 4.0), c + egui::vec2(0.0, 4.0)], s);
        },
    );
    // Hover only: a click on the caption is the button's (VIS-36 still
    // measures it).
    wpf::caption(&ui, o, 32.0, 432.0, t("New"), INK);
    if new.clicked() {
        let n = (1..)
            .map(|i| format!("{} {i}", t("Account")))
            .find(|n| m.sec.account_named(n).is_none())
            .unwrap_or_default();
        let mut a = Account::new(&n, "", 2);
        a.must_change = true;
        m.account = Some(m.sec.add_account(a));
    }
    let r = at(o, [88.0, 430.0, 18.0, 19.0]);
    wpf::tool_button(&ui, r, t("Duplicate"), false, bar, |p, r, ink| {
        let s = egui::Stroke::new(1.0, ink);
        let b = egui::Rect::from_center_size(r.center(), egui::vec2(7.0, 7.0));
        p.rect_stroke(
            b.translate(egui::vec2(-1.0, -1.0)),
            0.0,
            s,
            egui::StrokeKind::Inside,
        );
        p.rect_stroke(
            b.translate(egui::vec2(1.0, 1.0)),
            0.0,
            s,
            egui::StrokeKind::Inside,
        );
    });
    let can_delete = m.account.is_some_and(|id| id != 1);
    let r = at(o, [106.0, 430.0, 20.0, 19.0]);
    let del = wpf::tool_button(&ui, r, "−", can_delete, bar, |p, r, ink| {
        let c = r.center();
        let s = egui::Stroke::new(1.5, ink);
        p.line_segment([c - egui::vec2(4.0, 0.0), c + egui::vec2(4.0, 0.0)], s);
    });
    if del.clicked()
        && let Some(id) = m.account.take()
    {
        m.sec.accounts.retain(|a| a.id != id);
        m.passwords.remove(&id);
    }
}

/// The selected account's details: name, password, set, description.
fn account_panel(ui: &mut egui::Ui, m: &mut Manage, id: u32) {
    let sets: Vec<(u32, String)> = m.sec.sets.iter().map(|s| (s.id, shown(&s.name))).collect();
    let pw = m.passwords.entry(id).or_default();
    let Some(a) = m.sec.accounts.iter_mut().find(|a| a.id == id) else {
        return;
    };
    ui.label(t("Name:"));
    ui.add_enabled(
        !a.is_guest(),
        egui::TextEdit::singleline(&mut a.name).id_salt("acc_name"),
    );
    if !a.is_guest() {
        ui.label(t("New password:"));
        ui.add(
            egui::TextEdit::singleline(pw)
                .password(true)
                .hint_text(t("(unchanged)"))
                .id_salt("acc_password"),
        );
    }
    ui.label(t("Privilege Set"));
    egui::ComboBox::from_id_salt("acc_set")
        .selected_text(
            sets.iter()
                .find(|s| s.0 == a.privilege_set)
                .map_or("", |s| s.1.as_str()),
        )
        .show_ui(ui, |ui| {
            for (sid, n) in &sets {
                ui.selectable_value(&mut a.privilege_set, *sid, n);
            }
        });
    ui.label(t("Description:"));
    ui.add(egui::TextEdit::singleline(&mut a.description).id_salt("acc_desc"));
    if !a.is_guest() {
        ui.checkbox(
            &mut a.must_change,
            t("User must change password on next sign-in"),
        );
    }
}

fn sets_tab(ui: &mut egui::Ui, m: &mut Manage, d: &crate::Doc) {
    ui.horizontal(|ui| {
        if ui.button(t("New")).clicked() {
            let n = (1..)
                .map(|i| format!("{} {i}", t("Privilege Set")))
                .find(|n| m.sec.set_named(n).is_none())
                .unwrap_or_default();
            // SEC-02 §2.2: everything refused, `fmreauthenticate10`.
            m.set = Some(m.sec.new_set(&n));
        }
        if ui
            .add_enabled(m.set.is_some(), egui::Button::new(t("Duplicate")))
            .clicked()
            && let Some(mut s) = m.set.and_then(|id| m.sec.set(id)).cloned()
        {
            s.name = format!("{} 2", s.name);
            // A copy of a built-in set gets its privileges spelled out.
            if s.full_access() {
                s.records = Some(RecordAccess::ALL);
                s.flags = u16::MAX;
            }
            m.set = Some(m.sec.add_set(s));
        }
        let used = |id: u32| m.sec.accounts.iter().any(|a| a.privilege_set == id);
        let can_delete = m.set.is_some_and(|id| id > 3 && !used(id));
        if ui
            .add_enabled(can_delete, egui::Button::new(t("Delete")))
            .clicked()
            && let Some(id) = m.set.take()
        {
            m.sec.sets.retain(|s| s.id != id);
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("sets_list")
        .max_height(120.0)
        .show(ui, |ui| {
            for s in &m.sec.sets {
                if ui
                    .selectable_label(m.set == Some(s.id), shown(&s.name))
                    .clicked()
                {
                    m.set = Some(s.id);
                }
            }
        });
    ui.separator();
    let Some(id) = m.set else { return };
    if id <= 3 {
        ui.label(t("Built-in privilege sets cannot be changed."));
        return;
    }
    let extended = &mut m.sec.extended;
    let Some(s) = m.sec.sets.iter_mut().find(|s| s.id == id) else {
        return;
    };
    egui::ScrollArea::vertical()
        .id_salt("set_edit")
        .max_height(420.0)
        .show(ui, |ui| {
            egui::Grid::new("set_head").num_columns(2).show(ui, |ui| {
                ui.label(t("Name:"));
                ui.add(egui::TextEdit::singleline(&mut s.name).id_salt("set_name"));
                ui.end_row();
                ui.label(t("Description:"));
                ui.add(egui::TextEdit::singleline(&mut s.description).id_salt("set_desc"));
                ui.end_row();
            });
            records_choice(ui, s, d, &mut m.custom);
            ui.collapsing(t("Layouts"), |ui| {
                items_grid(
                    ui,
                    s,
                    security::LAYOUTS,
                    t("All layouts"),
                    false,
                    d.db.layouts.iter().map(|l| (l.id, l.name.clone())),
                );
            });
            ui.collapsing(t("Scripts"), |ui| {
                let scripts: Vec<(u32, String)> = fmp12::scripts::scripts(&d.file)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|s| !s.is_folder() && !s.is_separator())
                    .map(|s| (s.id, s.name))
                    .collect();
                items_grid(
                    ui,
                    s,
                    security::SCRIPTS,
                    t("All scripts"),
                    true,
                    scripts.into_iter(),
                );
            });
            ui.collapsing(t("Value Lists"), |ui| {
                let mut v = s.item_access(security::VALUE_LISTS, None);
                if access_combo(ui, "vl_all", &mut v, false) {
                    s.set_item_access(security::VALUE_LISTS, None, v);
                }
            });
            ui.collapsing(t("Extended Privileges"), |ui| {
                for e in extended.iter_mut() {
                    let mut on = e.sets.contains(&id);
                    if ui
                        .checkbox(&mut on, format!("{} ({})", e.description, e.keyword))
                        .changed()
                    {
                        if on {
                            e.sets.insert(id);
                        } else {
                            e.sets.remove(&id);
                        }
                    }
                }
            });
            ui.collapsing(t("Other Privileges"), |ui| {
                for (f, label) in [
                    (flag::PRINT, "Allow printing"),
                    (flag::EXPORT, "Allow exporting"),
                    (flag::MANAGE_EXTENDED, "Manage extended privileges"),
                    (
                        flag::OVERRIDE_VALIDATION,
                        "Allow user to override data validation warnings",
                    ),
                    (
                        flag::CHANGE_PASSWORD,
                        "Allow user to modify their own password",
                    ),
                ] {
                    let mut on = s.flags & f != 0;
                    if ui.checkbox(&mut on, t(label)).changed() {
                        s.set_flag(f, on);
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(t("Minimum password length:"));
                    ui.add(egui::DragValue::new(&mut s.min_password).range(0..=255));
                });
                ui.horizontal(|ui| {
                    ui.label(t("Available menu commands:"));
                    let mut menus = s.menus();
                    let label = |m: Menus| match m {
                        Menus::All => t("All"),
                        Menus::EditingOnly => t("Editing only"),
                        Menus::Minimum => t("Minimum"),
                    };
                    egui::ComboBox::from_id_salt("set_menus")
                        .selected_text(label(menus))
                        .show_ui(ui, |ui| {
                            for x in [Menus::All, Menus::EditingOnly, Menus::Minimum] {
                                ui.selectable_value(&mut menus, x, label(x));
                            }
                        });
                    if menus != s.menus() {
                        s.set_menus(menus);
                    }
                });
            });
        });
}

/// SEC-02 S23: OK with a full access account that has no password.
pub const NO_PASSWORD_ALERT: &str = "Un ou plusieurs comptes disposant de l'intégralité des autorisations d'accès n'ont pas de mot de passe. Cette situation constitue un risque pour la sécurité. Souhaitez-vous autoriser cette situation ?";

/// [`NO_PASSWORD_ALERT`] in the interface's language.
fn no_password_alert() -> &'static str {
    l(
        NO_PASSWORD_ALERT,
        "One or more accounts with full access privileges have no password. This is a security risk. Do you want to allow this?",
    )
}

/// The *Enregistrements* choice `c` in the interface's language
/// (FileMaker's English names; fmstore's are French).
fn records_text(c: fmstore::privileges::RecordAccess) -> &'static str {
    use fmstore::privileges::RecordAccess as R;
    if i18n::french() {
        return c.label();
    }
    match c {
        R::CreateEditDelete => "Create, edit, and delete in all tables",
        R::CreateEdit => "Create and edit in all tables",
        R::ViewOnly => "View only in all tables",
        R::NoAccess => "All no access",
        R::Custom => "Custom privileges...",
    }
}

/// Whether an active full access FileMaker account will have no password
/// (SEC-01 §2.1: each account checked against the empty password, a new
/// password typed in the dialog counting).
fn no_password_full_access(m: &Manage) -> bool {
    m.sec.accounts.iter().any(|a| {
        a.privilege_set == 1
            && a.active
            && !a.is_guest()
            && a.kind == 0
            && match m.passwords.get(&a.id).filter(|p| !p.is_empty()) {
                Some(_) => false,
                None => a.check_password(""),
            }
    })
}

/// *Enregistrements* (SEC-02 §2.2) as its drop-down shows a set.
fn records_label(s: &PrivilegeSet) -> &'static str {
    use fmstore::privileges::RecordAccess as R;
    let all = |a: &RecordAccess| a.fields == FIELDS_ALL;
    let choice = match (s.tables.is_empty(), s.records) {
        (true, None) => R::NoAccess,
        (true, Some(a)) if all(&a) => match [a.create, a.view, a.edit, a.delete] {
            [Level::Yes, Level::Yes, Level::Yes, Level::Yes] => R::CreateEditDelete,
            [Level::Yes, Level::Yes, Level::Yes, Level::No] => R::CreateEdit,
            [Level::No, Level::Yes, Level::No, Level::No] => R::ViewOnly,
            _ => R::Custom,
        },
        _ => R::Custom,
    };
    records_text(choice)
}

/// The *Enregistrements* drop-down: the four whole-file choices, or
/// *Autorisations d'accès personnalisées...*, which opens [`CustomRecords`].
fn records_choice(
    ui: &mut egui::Ui,
    s: &mut PrivilegeSet,
    d: &crate::Doc,
    custom: &mut Option<CustomRecords>,
) {
    use fmstore::privileges::RecordAccess as R;
    let cur = records_label(s);
    let mut pick = None;
    ui.horizontal(|ui| {
        let lab = ui.label(t("Records"));
        egui::ComboBox::from_id_salt("set_records")
            .selected_text(cur)
            .width(330.0)
            .show_ui(ui, |ui| {
                for c in R::ALL {
                    if c == R::Custom {
                        ui.separator();
                    }
                    if ui
                        .selectable_label(records_text(c) == cur, records_text(c))
                        .clicked()
                    {
                        pick = Some(c);
                    }
                }
            })
            .response
            .labelled_by(lab.id);
    });
    let Some(c) = pick else { return };
    let whole = Some;
    match c {
        R::CreateEditDelete => {
            (s.records, s.tables) = (whole(RecordAccess::ALL), Default::default())
        }
        R::CreateEdit => {
            s.records = whole(RecordAccess {
                delete: Level::No,
                ..RecordAccess::ALL
            });
            s.tables.clear();
        }
        R::ViewOnly => (s.records, s.tables) = (whole(RecordAccess::VIEW), Default::default()),
        R::NoAccess => (s.records, s.tables) = (None, Default::default()),
        R::Custom => *custom = Some(CustomRecords::of(s, d)),
    }
}

impl CustomRecords {
    /// The dialog over set `s`: one row per table of the file, then [Toute
    /// nouvelle table] (a new set: every cell `-`).
    fn of(s: &PrivilegeSet, d: &crate::Doc) -> CustomRecords {
        let mut rows: Vec<RecordRow> =
            d.db.tables
                .iter()
                .map(|t| {
                    let own = s.tables.get(&t.id);
                    RecordRow {
                        table: Some(t.id),
                        name: t.name.clone(),
                        access: own.map(|a| a.access),
                        fields: own.map(|a| a.fields.clone()).unwrap_or_default(),
                        limits: own.map(|a| a.limits.clone()).unwrap_or_default(),
                    }
                })
                .collect();
        rows.push(RecordRow {
            table: None,
            name: l("[Toute nouvelle table]", "[Any New Table]").into(),
            access: s.records,
            fields: BTreeMap::new(),
            limits: Default::default(),
        });
        CustomRecords {
            set: s.id,
            rows,
            selected: BTreeSet::new(),
            calc: None,
            fields: None,
        }
    }

    /// The rights of the first selected row (`-` rows read as all `non`).
    fn first(&self) -> Option<RecordAccess> {
        let i = *self.selected.first()?;
        Some(self.rows[i].access.unwrap_or(RecordAccess::NONE))
    }

    /// Sets the selected rows' rights with `f`.
    fn apply(&mut self, f: impl Fn(&mut RecordAccess)) {
        for &i in &self.selected {
            let a = self.rows[i].access.get_or_insert(RecordAccess::NONE);
            f(a);
        }
    }
}

fn yes_no(l_: Level) -> &'static str {
    match l_ {
        Level::Yes => l("oui", "yes"),
        Level::No => l("non", "no"),
        Level::Limited => l("limité…", "limited…"),
    }
}

fn fields_label(f: u8) -> &'static str {
    match f {
        FIELDS_ALL => l("toutes", "all"),
        FIELDS_LIMITED => l("limité…", "limited…"),
        _ => l("aucune", "none"),
    }
}

fn field_label(v: u8) -> &'static str {
    match v {
        security::MODIFIABLE => l("modifiable", "modifiable"),
        security::VIEW_ONLY => l("lecture seule", "view only"),
        _ => l("accès refusé", "no access"),
    }
}

/// *Privilèges personnalisés d'accès aux enregistrements* (SEC-02 §2.5):
/// the table's rows, *Privilèges :* five menus setting the selected rows,
/// *Sélectionner tout*, OK, *Annuler*; « limité… » opens *Calcul* (a
/// record right) or the field list (*Rubriques*).
fn custom_records_ui(ctx: &egui::Context, m: &mut Manage, d: &crate::Doc) {
    let Some(c) = m.custom.as_mut() else { return };
    let mut close = None;
    egui::Modal::new(egui::Id::NULL.with("custom_records")).show(ctx, |ui| {
        ui.set_min_width(640.0);
        ui.heading(l(
            "Privilèges personnalisés d'accès aux enregistrements",
            "Custom Record Privileges",
        ));
        egui::Grid::new("custom_records_grid")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    l("Nom de la table", "Table Name"),
                    l("Affichage", "View"),
                    l("Edition", "Edit"),
                    l("Création", "Create"),
                    l("Suppression", "Delete"),
                    l("Accès aux rubriques", "Field Access"),
                ] {
                    ui.strong(h);
                }
                ui.end_row();
                for (i, r) in c.rows.iter().enumerate() {
                    let on = c.selected.contains(&i);
                    if ui.selectable_label(on, &r.name).clicked() {
                        if on {
                            c.selected.remove(&i);
                        } else {
                            c.selected.insert(i);
                        }
                    }
                    match r.access {
                        None => {
                            for _ in 0..5 {
                                ui.label("-");
                            }
                        }
                        Some(a) => {
                            for x in [a.view, a.edit, a.create, a.delete] {
                                ui.label(yes_no(x));
                            }
                            ui.label(fields_label(a.fields));
                        }
                    }
                    ui.end_row();
                }
            });
        ui.separator();
        let any = !c.selected.is_empty();
        let first = c.first();
        ui.label(l("Privilèges :", "Set Privileges:"));
        let mut pending_calc = None;
        let mut open_fields = false;
        egui::Grid::new("custom_records_menus").show(ui, |ui| {
            // (label, current, choices with « limité… », action index)
            let menus: [(&str, Option<Level>, bool, usize); 4] = [
                (l("Affichage", "View"), first.map(|a| a.view), true, 1),
                (l("Edition", "Edit"), first.map(|a| a.edit), true, 2),
                (l("Création", "Create"), first.map(|a| a.create), false, 0),
                (l("Suppression", "Delete"), first.map(|a| a.delete), true, 3),
            ];
            for (label, cur, limited, action) in menus {
                let lab = ui.label(label);
                // *Edition* is greyed while *Affichage* is `non`.
                let enabled = any && !(action == 2 && first.is_some_and(|a| a.view == Level::No));
                let mut pick = None;
                ui.add_enabled_ui(enabled, |ui| {
                    egui::ComboBox::from_id_salt(("custom_menu", action))
                        .selected_text(cur.map_or("", yes_no))
                        .show_ui(ui, |ui| {
                            let mut choices = vec![Level::Yes];
                            if limited {
                                choices.push(Level::Limited);
                            }
                            choices.push(Level::No);
                            for x in choices {
                                if ui.selectable_label(cur == Some(x), yes_no(x)).clicked() {
                                    pick = Some(x);
                                }
                            }
                        })
                        .response
                        .labelled_by(lab.id);
                });
                match pick {
                    Some(Level::Limited) => pending_calc = Some(action),
                    Some(x) => c.apply(|a| {
                        match action {
                            0 => a.create = x,
                            1 => a.view = x,
                            2 => a.edit = x,
                            _ => a.delete = x,
                        }
                        if action == 1 && x == Level::No {
                            a.edit = Level::No;
                        }
                    }),
                    None => {}
                }
                ui.end_row();
            }
            let lab = ui.label(l("Rubriques", "Field Access"));
            let cur = first.map(|a| a.fields);
            let mut pick = None;
            ui.add_enabled_ui(any, |ui| {
                egui::ComboBox::from_id_salt("custom_menu_fields")
                    .selected_text(cur.map_or("", fields_label))
                    .show_ui(ui, |ui| {
                        for x in [FIELDS_ALL, FIELDS_LIMITED, FIELDS_NONE] {
                            if ui
                                .selectable_label(cur == Some(x), fields_label(x))
                                .clicked()
                            {
                                pick = Some(x);
                            }
                        }
                    })
                    .response
                    .labelled_by(lab.id);
            });
            match pick {
                Some(FIELDS_LIMITED) => open_fields = true,
                Some(x) => c.apply(|a| a.fields = x),
                None => {}
            }
            ui.end_row();
        });
        if let Some(action) = pending_calc
            && let Some(&i) = c.selected.first()
        {
            let table = c.rows[i].table.unwrap_or(0);
            let text = m
                .limits
                .get(&(c.set, table, action))
                .cloned()
                .or_else(|| {
                    let x = c.rows[i].limits[action].as_ref()?;
                    let names = fmp12::calc::FileNames::load(&d.file).ok()?;
                    let to = fmp12::calc::context(&x.context).unwrap_or(0);
                    fmp12::calc::decompile(&x.tokens, to, &names).ok()
                })
                .unwrap_or_default();
            let to =
                d.db.occurrences
                    .iter()
                    .find(|o| o.base_table == table)
                    .map_or(0, |o| o.id);
            c.calc = Some((action, text, to, String::new(), String::new()));
        }
        if open_fields && let Some(&i) = c.selected.first() {
            let r = &c.rows[i];
            let limited = r.access.is_some_and(|a| a.fields == FIELDS_LIMITED);
            let list = r
                .table
                .and_then(|t| d.db.table(t))
                .map(|t| {
                    t.fields
                        .iter()
                        .map(|f| {
                            // `accès refusé` at first (SEC-02 §2.5).
                            let v = r.fields.get(&f.id).copied().filter(|_| limited);
                            (f.id, f.name.clone(), v.unwrap_or(security::NO_ACCESS))
                        })
                        .collect()
                })
                .unwrap_or_default();
            c.fields = Some((i, list, BTreeSet::new()));
        }
        ui.horizontal(|ui| {
            if ui.button(l("Sélectionner tout", "Select All")).clicked() {
                c.selected = (0..c.rows.len()).collect();
            }
            if ui.button("OK").clicked() {
                close = Some(true);
            }
            if ui.button(t("Cancel")).clicked() {
                close = Some(false);
            }
        });
    });
    limit_calc_ui(ctx, m, d);
    field_list_ui(ctx, m);
    match close {
        Some(true) => {
            let Some(c) = m.custom.take() else { return };
            let Some(s) = m.sec.sets.iter_mut().find(|s| s.id == c.set) else {
                return;
            };
            s.tables.clear();
            for r in c.rows {
                match (r.table, r.access) {
                    (None, a) => s.records = a,
                    (Some(t), Some(access)) => {
                        s.tables.insert(
                            t,
                            TableAccess {
                                access,
                                fields: r.fields,
                                limits: r.limits,
                            },
                        );
                    }
                    (Some(_), None) => {}
                }
            }
        }
        Some(false) => m.custom = None,
        None => {}
    }
}

/// *Calcul* for a « limité… » record right (SEC-02 §2.5): Specify
/// Calculation's panes (SCH-03 §2.7) with the Boolean notes. OK sets the
/// right of the selected rows to « limité… » and keeps the text, compiled
/// and stored with the set by OK in *Gérer la sécurité*.
fn limit_calc_ui(ctx: &egui::Context, m: &mut Manage, d: &crate::Doc) {
    let Some(c) = m.custom.as_mut() else { return };
    let Some((action, text, to, search, find)) = c.calc.as_mut() else {
        return;
    };
    let table = c
        .selected
        .first()
        .and_then(|&i| c.rows[i].table)
        .unwrap_or(0);
    let mut done = None;
    let title = l("Indiquer le calcul", "Specify Calculation");
    let shut = wpf::dialog(ctx, "sec_limit_calc", title, [890.0, 465.0], |ui| {
        let o = ui.max_rect().min - egui::vec2(1.0, 33.0);
        crate::manage_db::calc_panes(ui, o, text, (to, search, find), None, &d.db, table);
        let at = |x: f32, y: f32, w: f32| {
            egui::Rect::from_min_size(ui.max_rect().min + egui::vec2(x, y), egui::vec2(w, 22.0))
        };
        for (i, note) in [
            l("Le résultat du calcul doit être Booléen", "Calculation result must be Boolean"),
            l(
                "Valeurs non nulles = VRAI (accès autorisé). Valeurs nulles ou vides = FAUX (accès refusé).",
                "Non-zero values = TRUE (access granted). Zero or empty values = FALSE (access denied).",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            wpf::text_in(ui, at(11.0, 372.0 + 20.0 * i as f32, 700.0), note, note, wpf::INK);
        }
        if wpf::button(ui, at(750.0, 435.0, 60.0), "OK", true, false).clicked() {
            done = Some(true);
        }
        if wpf::button(ui, at(820.0, 435.0, 60.0), t("Cancel"), true, false).clicked() {
            done = Some(false);
        }
    });
    let done = if shut { Some(false) } else { done };
    if done == Some(true) {
        let action = *action;
        let text = text.clone();
        let tables: Vec<u32> = c
            .selected
            .iter()
            .map(|&i| c.rows[i].table.unwrap_or(0))
            .collect();
        c.apply(|a| match action {
            0 => a.create = Level::Limited,
            1 => a.view = Level::Limited,
            2 => a.edit = Level::Limited,
            _ => a.delete = Level::Limited,
        });
        for t in tables {
            m.limits.insert((c.set, t, action), text.clone());
        }
    }
    if done.is_some()
        && let Some(c) = m.custom.as_mut()
    {
        c.calc = None;
    }
}

/// *Privilèges personnalisés d'accès aux rubriques* (SEC-02 §2.5): one row
/// per field, *Privilège :* `modifiable` / `lecture seule` / `accès
/// refusé` for the selected rows, *Sélectionner tout*, OK, *Annuler*. OK
/// makes the table's *Rubriques* « limité… » with this list.
fn field_list_ui(ctx: &egui::Context, m: &mut Manage) {
    let Some(c) = m.custom.as_mut() else { return };
    let Some((row, list, selected)) = c.fields.as_mut() else {
        return;
    };
    let mut close = None;
    let name = c.rows[*row].name.clone();
    egui::Modal::new(egui::Id::NULL.with("custom_fields")).show(ctx, |ui| {
        ui.set_min_width(420.0);
        ui.heading(l(
            "Privilèges personnalisés d'accès aux rubriques",
            "Custom Field Privileges",
        ));
        ui.label(format!(
            "{} \"{name}\"",
            l(
                "Privilèges d'accès aux rubriques pour :",
                "Field privileges for:"
            )
        ));
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                egui::Grid::new("custom_fields_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong(l("Nom", "Name"));
                        ui.strong(l("Privilège", "Privilege"));
                        ui.end_row();
                        for (i, (_, n, v)) in list.iter().enumerate() {
                            let on = selected.contains(&i);
                            if ui.selectable_label(on, n).clicked() {
                                if on {
                                    selected.remove(&i);
                                } else {
                                    selected.insert(i);
                                }
                            }
                            ui.label(field_label(*v));
                            ui.end_row();
                        }
                    });
            });
        ui.horizontal(|ui| {
            ui.label(l("Privilège :", "Privilege:"));
            for v in [
                security::MODIFIABLE,
                security::VIEW_ONLY,
                security::NO_ACCESS,
            ] {
                let all = !selected.is_empty() && selected.iter().all(|&i| list[i].2 == v);
                if ui
                    .add_enabled(
                        !selected.is_empty(),
                        egui::RadioButton::new(all, field_label(v)),
                    )
                    .clicked()
                {
                    for &i in selected.iter() {
                        list[i].2 = v;
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button(l("Sélectionner tout", "Select All")).clicked() {
                *selected = (0..list.len()).collect();
            }
            if ui.button("OK").clicked() {
                close = Some(true);
            }
            if ui.button(t("Cancel")).clicked() {
                close = Some(false);
            }
        });
    });
    if close == Some(true) {
        let fields: BTreeMap<u32, u8> = list
            .iter()
            .filter(|(_, _, v)| *v != security::NO_ACCESS)
            .map(|(f, _, v)| (*f, *v))
            .collect();
        let r = &mut c.rows[*row];
        r.access.get_or_insert(RecordAccess::NONE).fields = FIELDS_LIMITED;
        r.fields = fields;
    }
    if close.is_some() {
        c.fields = None;
    }
}

/// The *Privilèges étendus* tab (SEC-02 §2.6): *Mot-clé*, *Description*,
/// *Utilisé par les jeux de privilèges*, and *Créer…*.
fn extended_tab(ui: &mut egui::Ui, m: &mut Manage) {
    ui.separator();
    ui.strong(t("Extended Privileges"));
    egui::ScrollArea::vertical()
        .id_salt("extended_list")
        .max_height(140.0)
        .show(ui, |ui| {
            egui::Grid::new("extended_grid")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(l("Mot-clé", "Keyword"));
                    ui.strong(t("Description"));
                    ui.strong(l(
                        "Utilisé par les jeux de privilèges",
                        "Used by privilege sets",
                    ));
                    ui.end_row();
                    let mut ext: Vec<_> = m.sec.extended.iter().collect();
                    ext.sort_by_key(|e| e.id);
                    for e in ext {
                        ui.label(&e.keyword);
                        ui.label(&e.description);
                        let used: Vec<String> = e
                            .sets
                            .iter()
                            .filter_map(|id| m.sec.set(*id))
                            .map(|s| shown(&s.name))
                            .collect();
                        ui.label(used.join(", "));
                        ui.end_row();
                    }
                });
        });
    if ui.button(l("Créer…", "New…")).clicked() {
        m.extended = Some(Default::default());
    }
}

/// *Modifier le privilège étendu* (SEC-02 §2.6): *Mot-clé*, *Description*,
/// *Accès* (the sets, all unchecked for a new one), OK, *Annuler*.
fn extended_editor_ui(ctx: &egui::Context, m: &mut Manage) {
    let Some((keyword, description, sets)) = m.extended.as_mut() else {
        return;
    };
    let mut close = None;
    let mut error = None;
    egui::Modal::new(egui::Id::NULL.with("extended_editor")).show(ctx, |ui| {
        ui.set_min_width(420.0);
        ui.heading(l("Modifier le privilège étendu", "Edit Extended Privilege"));
        egui::Grid::new("extended_editor_grid").show(ui, |ui| {
            let lab = ui.label(l("Mot-clé :", "Keyword:"));
            ui.add(egui::TextEdit::singleline(keyword).id_salt("ext_keyword"))
                .labelled_by(lab.id);
            ui.end_row();
            let lab = ui.label(t("Description:"));
            ui.add(egui::TextEdit::singleline(description).id_salt("ext_description"))
                .labelled_by(lab.id);
            ui.end_row();
        });
        ui.label(l("Accès :", "Access:"));
        for s in &m.sec.sets {
            let mut on = sets.contains(&s.id);
            if ui.checkbox(&mut on, shown(&s.name)).changed() {
                if on {
                    sets.insert(s.id);
                } else {
                    sets.remove(&s.id);
                }
            }
        }
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                close = Some(true);
            }
            if ui.button(t("Cancel")).clicked() {
                close = Some(false);
            }
        });
    });
    if close == Some(true) {
        let k = keyword.trim().to_string();
        if k.is_empty()
            || m.sec
                .extended
                .iter()
                .any(|e| e.keyword.to_lowercase() == k.to_lowercase())
        {
            error = Some(format!(
                "{} « {k} »",
                l("Mot-clé vide ou déjà utilisé :", "Keyword empty or taken:")
            ));
        } else {
            let (d, s) = (description.clone(), std::mem::take(sets));
            m.sec.add_extended(&k, &d, s);
            m.extended = None;
        }
    } else if close == Some(false) {
        m.extended = None;
    }
    if error.is_some() {
        m.error = error;
    }
}

/// Default access of layouts or scripts, and the items that have their own.
fn items_grid(
    ui: &mut egui::Ui,
    s: &mut PrivilegeSet,
    cat: u8,
    all: &str,
    script: bool,
    items: impl Iterator<Item = (u32, String)>,
) {
    // The item's access; a layout also has the records' through it, given
    // with the layout's own when that leaves « no access ».
    let row = |ui: &mut egui::Ui, s: &mut PrivilegeSet, id: Option<u32>| {
        let mut v = s.item_access(cat, id);
        let closed = v == security::NO_ACCESS;
        if access_combo(ui, (cat, id), &mut v, script) {
            s.set_item_access(cat, id, v);
            if cat == security::LAYOUTS && closed {
                s.set_item(cat, id, v, security::MODIFIABLE);
            }
        }
        if cat == security::LAYOUTS {
            let mut r = s.item_records(id);
            if access_combo(ui, (cat, id, "records"), &mut r, false) {
                s.set_item(cat, id, v, r);
            }
        }
        ui.end_row();
    };
    egui::Grid::new(("items", cat))
        .striped(true)
        .show(ui, |ui| {
            if cat == security::LAYOUTS {
                ui.label("");
                ui.label(t("Layouts"));
                ui.label(t("Records via this layout"));
                ui.end_row();
            }
            ui.label(all);
            row(ui, s, None);
            for (id, name) in items {
                ui.label(name);
                row(ui, s, Some(id));
            }
        });
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::ui_tests::{harness_for, shot};
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn blank() -> Vec<u8> {
        include_bytes!("../../fmp12/assets/blank.fmp12").to_vec()
    }

    /// A new file with table `fnd` and its text field `t` (it logs in as
    /// Admin by itself), Manage Security open on its privilege sets.
    fn advanced() -> Harness<'static, App> {
        let mut file =
            fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
        let mut db = engine::Database::load(&file).unwrap();
        let t = db.tables[0].id;
        let spec = fmp12::schema_edit::FieldSpec::new("t", fmp12::schema::DataType::Text);
        db.add_field(&mut file, t, &spec).unwrap();
        let mut app = App::default();
        app.open("Sec".into(), file.bytes().to_vec());
        app.open_security();
        app.security.manage.as_mut().unwrap().advanced = true;
        let mut h = harness_for(app);
        h.run_steps(3);
        h
    }

    fn manage<'a>(h: &'a mut Harness<'static, App>) -> &'a mut Manage {
        h.state_mut().security.manage.as_mut().unwrap()
    }

    /// The drop-down labelled `label` (among the labels of that text).
    #[track_caller]
    fn combo(h: &Harness<'static, App>, label: &str) {
        h.get_all_by_label(label)
            .find(|n| n.accesskit_node().role() == Role::ComboBox)
            .unwrap()
            .click();
    }

    /// Clicks the choice `label` of the open drop-down.
    #[track_caller]
    fn choose(h: &mut Harness<'static, App>, label: &str) {
        h.get_all_by_label(label)
            .rfind(|n| n.accesskit_node().role() != Role::Label)
            .unwrap()
            .click();
        h.run_steps(3);
    }

    /// SEC-02 §2.5 / S20: *Autorisations d'accès personnalisées…* opens the
    /// table grid with [Toute nouvelle table] and `-` cells; *Affichage* oui
    /// and *Rubriques* limité… (the field list, every field `accès refusé`
    /// at first, one made `lecture seule`) set the selected row; OK keeps
    /// it in the set. « limité… » on *Edition* opens *Calcul* with the
    /// Boolean notes; OK in *Gérer la sécurité* stores the set with its
    /// calculation, which reads back.
    #[test]
    fn sec02_custom_record_privileges() {
        let mut h = advanced();
        let id = {
            let m = manage(&mut h);
            let id = m.sec.new_set("PS1");
            m.set = Some(id);
            id
        };
        h.run_steps(3);
        combo(&h, t("Records"));
        h.run_steps(2);
        choose(
            &mut h,
            records_text(fmstore::privileges::RecordAccess::Custom),
        );
        assert!(manage(&mut h).custom.is_some());
        h.get_by_label(l(
            "Privilèges personnalisés d'accès aux enregistrements",
            "Custom Record Privileges",
        ));
        h.get_by_label(l("[Toute nouvelle table]", "[Any New Table]"));
        let rows = manage(&mut h).custom.as_ref().unwrap().rows.len();
        assert_eq!(h.query_all_by_label("-").count(), 5 * rows);
        let (table, fid, fname) = {
            let d = h.state().doc.as_ref().unwrap();
            let t = &d.db.tables[0];
            (t.name.clone(), t.fields[0].id, t.fields[0].name.clone())
        };
        h.get_by_label(&table).click();
        h.run_steps(2);
        combo(&h, l("Affichage", "View"));
        h.run_steps(2);
        choose(&mut h, l("oui", "yes"));
        combo(&h, l("Rubriques", "Field Access"));
        h.run_steps(2);
        choose(&mut h, l("limité…", "limited…"));
        h.get_by_label(&format!(
            "{} \"{table}\"",
            l(
                "Privilèges d'accès aux rubriques pour :",
                "Field privileges for:"
            )
        ));
        let n = manage(&mut h)
            .custom
            .as_ref()
            .unwrap()
            .fields
            .as_ref()
            .unwrap()
            .1
            .len();
        assert_eq!(
            h.query_all_by_label(field_label(security::NO_ACCESS))
                .count(),
            n + 1
        );
        shot(&mut h, "sec02_field_list");
        h.get_by_label(&fname).click();
        h.run_steps(2);
        h.get_all_by_label(l("lecture seule", "view only"))
            .find(|n| n.accesskit_node().role() == Role::RadioButton)
            .unwrap()
            .click();
        h.run_steps(2);
        h.get_all_by_label("OK").last().unwrap().click();
        h.run_steps(3);
        assert!(manage(&mut h).custom.as_ref().unwrap().fields.is_none());
        // « limité… » on Edition: Calcul with the Boolean notes.
        combo(&h, l("Edition", "Edit"));
        h.run_steps(2);
        choose(&mut h, l("limité…", "limited…"));
        h.get_by_label(l(
            "Le résultat du calcul doit être Booléen",
            "Calculation result must be Boolean",
        ));
        shot(&mut h, "sec02_limited_calc");
        manage(&mut h)
            .custom
            .as_mut()
            .unwrap()
            .calc
            .as_mut()
            .unwrap()
            .1 = "1".into();
        h.get_all_by_label("OK").last().unwrap().click();
        h.run_steps(3);
        shot(&mut h, "sec02_custom_records");
        h.get_all_by_label("OK").last().unwrap().click();
        h.run_steps(3);
        let tid = h.state().doc.as_ref().unwrap().db.tables[0].id;
        let m = manage(&mut h);
        assert!(m.custom.is_none());
        let s = m.sec.set(id).unwrap();
        let ta = &s.tables[&tid];
        assert_eq!(
            (ta.access.view, ta.access.edit),
            (Level::Yes, Level::Limited)
        );
        assert_eq!(ta.access.fields, FIELDS_LIMITED);
        assert_eq!(ta.fields, BTreeMap::from([(fid, security::VIEW_ONLY)]));
        assert_eq!(m.limits.get(&(id, tid, 2)).map(String::as_str), Some("1"));
        assert_eq!(
            records_label(s),
            records_text(fmstore::privileges::RecordAccess::Custom)
        );
        // OK (S23 answered, the full access login given): saved.
        m.advanced = false;
        m.no_password_allowed = true;
        m.confirm = Some(("Admin".into(), String::new()));
        let mut m = h.state_mut().security.manage.take().unwrap();
        let names = {
            let d = h.state().doc.as_ref().unwrap();
            fmp12::calc::FileNames::load(&d.file).unwrap()
        };
        h.state_mut().apply_security(&mut m, &names).unwrap();
        let f = &h.state().doc.as_ref().unwrap().file;
        let sec = Security::load(f).unwrap();
        let ta = &sec.set(id).unwrap().tables[&tid];
        assert_eq!(ta.access.edit, Level::Limited);
        assert!(ta.limits[2].is_some());
        assert!(Security::check(f).unwrap().is_empty());
    }

    /// SEC-02 S23 (SEC-01 L09): OK while `Admin` (full access) has no
    /// password shows the alert; *Annuler* goes back to the dialog,
    /// *Autoriser* goes on to the full access login.
    #[test]
    fn sec02_s23_no_password_alert() {
        let mut app = App::default();
        app.open("Sec".into(), blank());
        app.open_security();
        let mut h = harness_for(app);
        h.run_steps(3);
        h.get_by_label("OK").click();
        h.run_steps(3);
        h.get_by_label(no_password_alert());
        shot(&mut h, "sec02_s23_alert");
        assert!(manage(&mut h).confirm.is_none());
        h.get_all_by_label(t("Cancel")).last().unwrap().click();
        h.run_steps(3);
        assert!(h.query_by_label(no_password_alert()).is_none());
        assert!(manage(&mut h).confirm.is_none());
        h.get_by_label("OK").click();
        h.run_steps(3);
        h.get_by_label(l("Autoriser", "Allow")).click();
        h.run_steps(3);
        assert!(h.query_by_label(no_password_alert()).is_none());
        assert!(manage(&mut h).confirm.is_some());
        h.get_by_label(t("Confirm Full Access Login"));
    }

    /// SEC-02 §2.6: *Créer…* opens *Modifier le privilège étendu* (*Mot-clé*,
    /// *Description*, *Accès* all unchecked); OK adds it with the sets
    /// checked, numbered 12.
    #[test]
    fn sec02_extended_privilege_editor() {
        let mut h = advanced();
        h.get_by_label(l("Créer…", "New…")).click();
        h.run_steps(3);
        h.get_by_label(l("Modifier le privilège étendu", "Edit Extended Privilege"));
        shot(&mut h, "sec02_extended_editor");
        let (k, d, sets) = manage(&mut h).extended.clone().unwrap();
        assert!(k.is_empty() && d.is_empty() && sets.is_empty());
        h.get_by_label(l("Mot-clé :", "Keyword:")).focus();
        h.get_by_label(l("Mot-clé :", "Keyword:"))
            .type_text("xtest");
        h.run_steps(2);
        let full = shown(&manage(&mut h).sec.set(1).unwrap().name);
        h.get_all_by_label(&full)
            .find(|n| n.accesskit_node().role() == Role::CheckBox)
            .unwrap()
            .click();
        h.run_steps(2);
        h.get_all_by_label("OK").last().unwrap().click();
        h.run_steps(3);
        let m = manage(&mut h);
        assert!(m.extended.is_none());
        let x = m
            .sec
            .extended
            .iter()
            .find(|e| e.keyword == "xtest")
            .unwrap();
        assert_eq!((x.id, x.sets.clone()), (12, BTreeSet::from([1])));
    }

    /// SEC-01 v1.7 §2.2: File Options › *Connexion via* unticked; the next
    /// opening shows « Ouvrir "<file>" » with the OS user name, the
    /// credential manager box off and greyed, *Se connecter*.
    #[test]
    fn sec01_v17_log_in_using_off_then_login_dialog() {
        let mut app = App::default();
        app.open("Sec".into(), blank());
        app.open_file_options();
        let mut h = harness_for(app);
        h.run_steps(3);
        let caption = if i18n::french() {
            "Connexion via :"
        } else {
            "Log in using:"
        };
        h.get_by_label(caption).click();
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        assert_eq!(
            Security::load(&fmp12::File::from_bytes(bytes.clone()).unwrap())
                .unwrap()
                .auto_login,
            None
        );

        let mut app = App::default();
        app.open("Sec".into(), bytes);
        assert!(app.doc.is_none());
        assert_eq!(app.security.login.as_ref().unwrap().account, os_user_name());
        if let Ok(u) = std::env::var("USERNAME") {
            assert_eq!(os_user_name(), u);
        }
        let mut h = harness_for(app);
        h.run_steps(3);
        shot(&mut h, "sec01_v17_login");
        h.get_by_label(&format!("{} \"Sec\"", t("Open")));
        h.get_by_label(&format!("{} \"Sec\".", t("Sign in to open")));
        let b = h
            .get_all_by_label(t(SAVE_PASSWORD))
            .find(|n| n.accesskit_node().role() == Role::CheckBox)
            .unwrap();
        assert!(b.accesskit_node().is_disabled());
        assert_ne!(
            b.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        h.state_mut().security.login.as_mut().unwrap().account = "Admin".into();
        h.run_steps(1);
        h.get_by_label(t("Log In")).click();
        h.run_steps(3);
        assert_eq!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .db
                .session()
                .unwrap()
                .account_name(),
            "Admin"
        );
    }

    /// SEC-01 v1.7: File › *Modifier mot de passe…* shows the step's
    /// dialog for the current account; OK changes its password.
    #[test]
    fn sec01_v17_change_password_menu() {
        use fmstore::accounts::{CHANGE_LABELS, CHANGE_STEP_TEXT};
        let mut app = App::default();
        app.open("Sec".into(), blank());
        let mut h = harness_for(app);
        h.run_steps(2);
        h.get_by_label(i18n::tr("File")).click();
        h.run_steps(2);
        h.get_by_label(l("Modifier mot de passe…", "Change Password…"))
            .click();
        h.run_steps(3);
        shot(&mut h, "sec01_v17_change_password");
        h.get_by_label(CHANGE_STEP_TEXT);
        h.get_by_label("Admin");
        h.get_by_label("Faible");
        h.state_mut().security.change = Some(vec!["".into(), "test123".into(), "test123".into()]);
        h.run_steps(2);
        h.get_all_by_label("OK").last().unwrap().click();
        h.run_steps(3);
        assert!(h.state().security.change.is_none());
        let db = &h.state().doc.as_ref().unwrap().db;
        let a = db.security().unwrap().account_named("Admin").unwrap();
        assert!(a.check_password("test123") && !a.check_password(""));
        let _ = CHANGE_LABELS;
    }

    use super::quality;

    /// SEC-01 §3.4 and §3.4a: every listed password gets its shown value,
    /// and the §4 properties hold.
    #[test]
    fn quality_on_the_spec_probes() {
        let probes = [
            ("pw1", "Faible"),
            ("Abcdef1!", "Faible"),
            ("Abcdefghijkl1", "Faible"),
            ("abcdefghijklmnopqrst", "Faible"),
            ("correcthorsebatterystaple", "Faible"),
            ("Xq7#mZ2$vL9", "Faible"),
            ("qwertyuiop12!A", "Faible"),
            ("Xq7#mZ2$vL9@", "Modérée"),
            ("xq7#mz2$vl9@", "Modérée"),
            ("Xq7mZ2vL9pW4", "Modérée"),
            ("Xq7mZ2vL9pW4kR8t", "Modérée"),
            ("xq7#mz2$vl9@pw4&", "Modérée"),
            ("Xq7#mZ2$vL9@Pw4", "Elevée"),
            ("Xq7#mZ2$vL9@Pw4&", "Elevée"),
            ("jwmvlaolftdpbgyjexhmmpcf", "Faible"),
            ("640206797016877313228171", "Faible"),
            ("GKFSufrdZSlB5e", "Faible"),
            ("lsZfYcMMDk*tXP", "Modérée"),
            ("0B26R08qzjI6", "Modérée"),
            ("P@ssw0rd2024", "Faible"),
            ("Ab1!Ab1!", "Faible"),
            ("Ab1!Ab1!Ab1!", "Modérée"),
            ("Ab1!Ab1!Ab1!Ab1!", "Elevée"),
            ("wbbr4qmw2wxfogo4mvn4a4", "Modérée"),
            ("tfq7xkwo886vompzom75", "Faible"),
            ("GtSnovm14TUOizwd1iaeOV4q", "Elevée"),
            ("mSrCGIZEGpSHqJmCiAhz", "Modérée"),
            ("Tr0ub4dor&3", "Faible"),
        ];
        for (pw, want) in probes {
            assert_eq!(quality(pw), want, "{pw}");
        }
        // One class only, up to 32 characters and past it: Faible.
        for n in 1..=40 {
            assert_eq!(quality(&"q".repeat(n)), "Faible");
            assert_eq!(quality(&"7".repeat(n)), "Faible");
        }
        // Modérée only from 12 characters, Elevée only from 15.
        let s = "Ab1!".repeat(20);
        for n in 1..=s.len() {
            let q = quality(&s[..n]);
            assert!(n >= 12 || q == "Faible", "{n}");
            assert!(n >= 15 || q != "Elevée", "{n}");
        }
        // No repetition penalty: a long repeat stays Elevée.
        assert_eq!(quality(&s), "Elevée");
        // Class changes weigh more than length: 14 characters with 9
        // changes beat 20 with 5.
        assert_eq!(quality("lsZfYcMMDk*tXP"), "Modérée");
        assert_eq!(quality("tfq7xkwo886vompzom75"), "Faible");
    }
}
