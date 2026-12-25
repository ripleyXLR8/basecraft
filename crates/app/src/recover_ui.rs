//! File › Recover… (STO-06 §2.1, `fmstore::recover`): pick the damaged
//! file (with *Check Consistency…*), name the recovered file (default
//! `fmstore::recover::output_name`, in the same folder), then the advanced
//! options, remembered for the session. Every analysis box off asks for
//! FileMaker's confirmation first. The source is only read; the result
//! alert is FileMaker's (French) text and `Recuperer.log` is appended next
//! to the source. Desktop only: the web build has no folder to write in.

use std::path::{Path, PathBuf};

use eframe::egui;
use fmstore::recover::{self, IndexTiming, Locks, Mode, Options};
use fmstore::runtime::RealFs;
use fmstore::session::{read_path, same_file, write_atomic};

use crate::{App, i18n};

pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return key;
    }
    match key {
        "Recover…" => "Récupérer…",
        "Open Damaged File" => "Ouvrir fichier endommagé",
        "Choose…" => "Choisir…",
        "Check Consistency…" => "Contrôler la cohérence...",
        "Open" => "Ouvrir",
        "Name Recovered File" => "Nommer le fichier récupéré",
        "Recovered file name:" => "Nom du fichier récupéré :",
        "Advanced Recovery Options" => "Options de récupération avancées",
        "Generate new file:" => "Générer un nouveau fichier :",
        "Copy file blocks as-is" => "Copier les blocs de fichier tels quels",
        "Copy logical structure (same as Compacted Copy)" => {
            "Copier la structure logique (identique à Copie compactée)"
        }
        "Scan and rebuild file (omit bad blocks)" => {
            "Analyser les blocs et reconstituer le fichier (omettre les blocs incorrects)"
        }
        "Scan record data; rebuild fields and tables (schema)" => {
            "Analyser les données d'enregistrement et reconstituer les rubriques et les tables (schéma)"
        }
        "Scan and rebuild scripts, layouts, etc. (structure)" => {
            "Analyser et reconstituer les scripts, les modèles, etc. (structure)"
        }
        "Rebuild field indexes" => "Reconstituer les index de rubrique",
        "Now" => "Maintenant",
        "Later (as needed)" => "Plus tard (en fonction des besoins)",
        "Delete cached settings (page setup, sort order, etc.)" => {
            "Supprimer les paramètres mis en cache (mise en page, ordre de tri, etc.)"
        }
        "Bypass startup script and layout" => "Contourner le script et le modèle de démarrage",
        "Recover" => "Récupérer",
        "Cancel" => "Annuler",
        "OK" => "OK",
        "The recovered file must not replace the damaged one." => {
            "Le fichier récupéré ne doit pas remplacer le fichier endommagé."
        }
        "A file with this name already exists. Choose another name." => {
            "Un fichier porte déjà ce nom. Choisissez un autre nom."
        }
        _ => key,
    }
}

enum Step {
    /// The damaged file, once picked.
    Select(Option<PathBuf>),
    /// Source, recovered file name.
    Name(PathBuf, String),
    /// Every analysis box off: FileMaker's confirmation.
    Confirm(PathBuf, String),
}

/// File › Recover…'s dialog; the options and the sources a failed as-is
/// copy locked stay for the session.
#[derive(Default)]
pub struct State {
    step: Option<Step>,
    opts: Option<Options>,
    locks: Locks,
}

impl App {
    pub(crate) fn open_recover(&mut self) {
        self.recovery.step = Some(Step::Select(None));
    }

    pub(crate) fn recover_dialog(&mut self, ctx: &egui::Context) {
        let Some(step) = self.recovery.step.take() else {
            return;
        };
        let mut opts = self.recovery.opts.unwrap_or_default();
        let mut next = Some(step);
        egui::Modal::new(egui::Id::NULL.with("recover")).show(ctx, |ui| {
            ui.set_min_width(520.0);
            next = match next.take() {
                Some(Step::Select(path)) => self.select(ui, path),
                Some(Step::Name(src, name)) => name_step(ui, &mut opts, src, name),
                Some(Step::Confirm(src, name)) => {
                    ui.label(recover::CONFIRM_NO_ANALYSIS);
                    ui.horizontal(|ui| {
                        if ui.button(t("OK")).clicked() {
                            self.run_recover(&src, &name, &opts);
                            None
                        } else if ui.button(t("Cancel")).clicked() {
                            Some(Step::Name(src.clone(), name.clone()))
                        } else {
                            Some(Step::Confirm(src.clone(), name.clone()))
                        }
                    })
                    .inner
                }
                None => None,
            };
        });
        // OK on the name step: straight to the recovery unless both
        // analysis boxes are off.
        if let Some(Step::Confirm(src, name)) = &next
            && !opts.needs_confirmation()
        {
            self.run_recover(&src.clone(), &name.clone(), &opts);
            next = None;
        }
        self.recovery.opts = Some(opts);
        self.recovery.step = next;
    }

    fn select(&mut self, ui: &mut egui::Ui, mut path: Option<PathBuf>) -> Option<Step> {
        ui.heading(t("Open Damaged File"));
        ui.horizontal(|ui| {
            ui.label(
                path.as_ref()
                    .map_or(String::new(), |p| p.display().to_string()),
            );
            if ui.button(t("Choose…")).clicked()
                && let Some(p) = crate::launch::pick_file(
                    rfd::FileDialog::new().add_filter("FileMaker", &["fmp12"]),
                )
            {
                path = Some(p);
            }
        });
        let mut out = Some(Step::Select(None));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(path.is_some(), egui::Button::new(t("Check Consistency…")))
                .clicked()
                && let Some(p) = &path
            {
                self.check_file(p);
            }
            if ui
                .add_enabled(path.is_some(), egui::Button::new(t("Open")))
                .clicked()
                && let Some(p) = &path
            {
                out = Some(Step::Name(p.clone(), recover::output_name(&file_name(p))));
            } else if ui.button(t("Cancel")).clicked() {
                out = None;
            }
        });
        match out {
            Some(Step::Select(_)) => Some(Step::Select(path)),
            other => other,
        }
    }

    fn check_file(&mut self, p: &Path) {
        let r = match read_path(p) {
            Ok(b) => recover::check(&b),
            Err(e) => {
                self.messages
                    .push((String::new(), format!("{}: {e}", p.display())));
                return;
            }
        };
        recover::append_log(&mut RealFs, p, now(), &r.log_lines(false));
        self.messages
            .push((t("Check Consistency…").into(), r.alert()));
    }

    fn run_recover(&mut self, src: &Path, name: &str, opts: &Options) {
        let out = src.with_file_name(name);
        let title = t("Recover…").to_string();
        // Another case or spelling of the source's name is the source too.
        let refused = if same_file(&out, src) {
            Some("The recovered file must not replace the damaged one.")
        } else if out.exists() {
            Some("A file with this name already exists. Choose another name.")
        } else {
            None
        };
        if let Some(why) = refused {
            self.messages.push((title, t(why).into()));
            return;
        }
        let bytes = match read_path(src) {
            Ok(b) => b,
            Err(e) => {
                self.messages
                    .push((title, format!("{}: {e}", src.display())));
                return;
            }
        };
        let (lines, alert) = match self.recovery.locks.recover(&file_name(src), &bytes, opts) {
            Ok((file, report)) => match write_atomic(&out, &file) {
                Ok(()) => (report.lines.clone(), report.alert()),
                Err(e) => (report.lines, format!("{}: {e}", out.display())),
            },
            Err(e) => (e.lines, e.alert),
        };
        recover::append_log(&mut RealFs, src, now(), &lines);
        self.messages.push((title, alert));
    }
}

fn name_step(ui: &mut egui::Ui, o: &mut Options, src: PathBuf, mut name: String) -> Option<Step> {
    ui.heading(t("Name Recovered File"));
    ui.horizontal(|ui| {
        ui.label(t("Recovered file name:"));
        ui.text_edit_singleline(&mut name);
    });
    ui.separator();
    ui.label(egui::RichText::new(t("Advanced Recovery Options")).strong());
    ui.label(t("Generate new file:"));
    for (m, label) in [
        (Mode::AsIs, "Copy file blocks as-is"),
        (
            Mode::Logical,
            "Copy logical structure (same as Compacted Copy)",
        ),
        (Mode::Rebuild, "Scan and rebuild file (omit bad blocks)"),
    ] {
        ui.radio_value(&mut o.mode, m, t(label));
    }
    ui.indent("recover_boxes", |ui| {
        ui.add_enabled_ui(o.mode == Mode::Rebuild, |ui| {
            ui.checkbox(
                &mut o.schema,
                t("Scan record data; rebuild fields and tables (schema)"),
            );
            ui.checkbox(
                &mut o.structure,
                t("Scan and rebuild scripts, layouts, etc. (structure)"),
            );
        });
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut o.indexes, t("Rebuild field indexes"));
        ui.add_enabled_ui(o.indexes, |ui| {
            ui.radio_value(&mut o.index_timing, IndexTiming::Now, t("Now"));
            ui.radio_value(
                &mut o.index_timing,
                IndexTiming::Later,
                t("Later (as needed)"),
            );
        });
    });
    ui.checkbox(
        &mut o.clear_cache,
        t("Delete cached settings (page setup, sort order, etc.)"),
    );
    ui.checkbox(&mut o.bypass_startup, t("Bypass startup script and layout"));
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!name.trim().is_empty(), egui::Button::new(t("Recover")))
            .clicked()
        {
            Some(Step::Confirm(src.clone(), name.clone()))
        } else if ui.button(t("Cancel")).clicked() {
            None
        } else {
            Some(Step::Name(src.clone(), name.clone()))
        }
    })
    .inner
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Now, on the computer's clock.
pub(crate) fn now() -> recover::LogTime {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let off = calc::functions::utc_offset_secs() / 60;
    recover::LogTime::from_unix_millis(ms, off as i16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recovered file replaces neither the source, however its name is
    /// spelled, nor a file already there.
    #[test]
    fn recover_replaces_no_file() {
        let dir = std::env::temp_dir().join(format!("basecraft-recover-ui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("Shop.fmp12");
        let bytes = fmp12::schema_edit::new_file("Shop").unwrap();
        std::fs::write(&src, &bytes).unwrap();
        std::fs::write(dir.join("Kept.fmp12"), b"kept").unwrap();
        let mut app = App::default();
        let mut names = vec!["Shop.fmp12", "./Shop.fmp12", "Kept.fmp12"];
        if cfg!(windows) {
            names.push("shop.FMP12");
        }
        for name in names {
            app.run_recover(&src, name, &Options::default());
            assert!(std::fs::read(&src).unwrap() == bytes, "{name}");
            assert_eq!(std::fs::read(dir.join("Kept.fmp12")).unwrap(), b"kept");
        }
        app.run_recover(&src, "New.fmp12", &Options::default());
        assert!(recover::check(&std::fs::read(dir.join("New.fmp12")).unwrap()).ok());
        let _ = std::fs::remove_dir_all(dir);
    }
}
