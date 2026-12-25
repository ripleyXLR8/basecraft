//! The app driven through `egui_kittest`: clicks and keys go through egui's
//! input like a user's. Set `BASECRAFT_SHOTS` to a folder to also render
//! each step to a PNG there (needs a wgpu adapter).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::*;
use fmp12::scripts::{Step, StepParams, id};

fn harness(name: &str) -> Option<Harness<'static, App>> {
    let mut app = tests::template(name)?;
    app.doc.as_mut()?.path = None;
    Some(harness_for(app))
}

pub(crate) fn harness_for(app: App) -> Harness<'static, App> {
    harness_dt(app, 0.25)
}

/// The controls on screen that take a click or the keyboard and have no
/// name for screen readers.
pub(crate) fn unnamed(h: &Harness<'_, App>) -> Vec<String> {
    use egui::accesskit::{Action, Role};
    (h.root().query_all(egui_kittest::kittest::by()))
        .filter(|n| {
            let a = n.accesskit_node();
            let takes = |x| a.data().supports_action(x);
            (takes(Action::Click) || takes(Action::Focus))
                && a.label().is_none_or(|l| l.trim().is_empty())
                // Selectable words, and egui's own scroll bars.
                && !matches!(a.role(), Role::Label | Role::ScrollBar)
        })
        .map(|n| {
            let a = n.accesskit_node();
            format!("{:?} {:?} at {:?}", a.role(), a.value(), n.rect())
        })
        .collect()
}

/// A harness whose steps last `step_dt` seconds (a double click needs
/// two clicks within 0.3 s).
pub(crate) fn harness_dt(app: App, step_dt: f32) -> Harness<'static, App> {
    Harness::builder()
        .with_step_dt(step_dt)
        .with_size([1060.0, 900.0])
        .with_accessibility_check(false)
        // eframe's native fallback for the glyphs egui's fonts lack (arrows).
        .with_context_setup(|ctx| {
            ctx.add_font_provider(std::sync::Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        .build_eframe(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            app
        })
}

/// Renders the window to `$BASECRAFT_SHOTS/<name>.png`.
pub(crate) fn shot(h: &mut Harness<'_, App>, name: &str) {
    let Some(dir) = std::env::var_os("BASECRAFT_SHOTS") else {
        return;
    };
    // One render at a time: parallel wgpu devices crashed the driver here.
    static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let img = h.render().unwrap();
    img.save(std::path::Path::new(&dir).join(format!("{name}.png")))
        .unwrap();
}

#[test]
fn script_workspace_flow() {
    let Some(mut h) = harness("Tasks") else {
        return;
    };
    h.run_steps(3);
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::S,
    );
    h.run_steps(3);
    assert!(h.state().workspace.open);
    shot(&mut h, "10_ws_open");

    // Pick a script and one of its steps.
    h.get_by_label("Sort by Name").click();
    h.run_steps(2);
    h.get_by_label_contains(step(39)).click();
    h.run_steps(2);
    shot(&mut h, "11_ws_step_selected");

    // Add Set Variable from the palette, after the selected step.
    // In Favorites and in Control.
    h.get_all_by_label(step(id::SET_VARIABLE))
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    shot(&mut h, "12_ws_step_added");
    let steps = |h: &Harness<'_, App>| -> Vec<Step> {
        let ws = &h.state().workspace;
        ws.scripts
            .iter()
            .find(|s| s.name == "Sort by Name")
            .unwrap()
            .steps
            .clone()
    };
    assert_eq!(steps(&h).len(), 2);
    assert_eq!(steps(&h)[1].id, id::SET_VARIABLE);

    // Edit its parameters: the name, then the value (compiled on focus loss).
    h.get_by_label(tr("Name:")).focus();
    h.run_steps(1);
    h.get_by_label(tr("Name:")).type_text("$count");
    h.run_steps(1);
    h.get_by_label(tr("Value:")).focus();
    h.run_steps(1);
    h.get_by_label(tr("Value:"))
        .type_text("Get ( FoundCount ) + 1");
    h.run_steps(1);
    h.get_by_label(tr("Name:")).focus();
    h.run_steps(2);
    shot(&mut h, "13_ws_params_edited");
    let StepParams::SetVariable { name, value, .. } = &steps(&h)[1].params else {
        panic!("not Set Variable")
    };
    assert_eq!(name, "$count");
    assert!(value.is_some(), "value not compiled");

    // Move it up, then disable it.
    // (the status toolbar has a sort ↑ too)
    h.get_all_by_label("\u{2191}")
        .find(|n| n.rect().top() > 90.0)
        .unwrap()
        .click();
    h.run_steps(2);
    assert_eq!(steps(&h)[0].id, id::SET_VARIABLE);
    h.get_by_label(tr("Disable/Enable")).click();
    h.run_steps(2);
    assert!(!steps(&h)[0].enabled);
    shot(&mut h, "14_ws_moved_disabled");

    // A new script with a Beep, run, then Save.
    h.get_by_label(tr("New Script")).click();
    h.run_steps(2);
    shot(&mut h, "15_ws_new_script_rename");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    // Beep is in a closed category: search for it.
    palette_search(&h).focus();
    h.run_steps(1);
    palette_search(&h).type_text(&step(id::BEEP).to_lowercase());
    h.run_steps(2);
    shot(&mut h, "15b_ws_palette_search");
    h.get_by_label(step(id::BEEP)).click();
    h.run_steps(2);
    h.get_by_label(tr("Run")).click();
    h.run_steps(3);
    shot(&mut h, "16_ws_ran");
    let app = h.state();
    assert!(!app.workspace.dirty, "Run saves first");
    assert!(
        app.engine
            .as_ref()
            .unwrap()
            .scripts
            .iter()
            .any(|s| s.name == tr("New Script") && s.steps.len() == 1)
    );
    assert!(app.dirty, "saved scripts make the file dirty");

    // File › Save to a copy (Ctrl+S sorts, as in FileMaker): the new
    // script is written with the script catalog digest (key 8), so
    // FileMaker opens the file.
    let out = std::env::temp_dir().join("basecraft_ui_ws_save.fmp12");
    h.state_mut().doc.as_mut().unwrap().path = Some(out.clone());
    // (the workspace's window is over the menu bar)
    let ctx = h.ctx.clone();
    h.state_mut().save(&ctx);
    h.run_steps(3);
    shot(&mut h, "17_saved");
    let app = h.state();
    assert!(!app.dirty);
    assert!(app.messages.is_empty(), "{:?}", app.messages);
    let back = fmp12::scripts::scripts(&fmp12::File::open(&out).unwrap()).unwrap();
    assert!(back.iter().any(|s| s.name == tr("New Script")));
    let _ = std::fs::remove_file(out);
}

/// Contacts opens on its named layout, Contact Details, unsorted (APP-02
/// v1.1 §2.6; the old rule opened the Contact List, sorted by its
/// OnLayoutEnter); the Contact List sorts itself when entered.
#[test]
fn contacts_opens_sorted() {
    let Some(mut h) = harness("Contacts") else {
        return;
    };
    h.run_steps(4);
    shot(&mut h, "01_contacts_open");
    let app = h.state_mut();
    let d = app.doc.as_ref().unwrap();
    assert_eq!(d.layouts[app.layout].name, "Contact Details");
    let t = app.table().unwrap();
    assert_ne!(app.sorted.get(&t), Some(&true));
    let list = d
        .layouts
        .iter()
        .position(|l| l.name == "Contact List")
        .unwrap();
    app.go_to_layout(list);
    h.run_steps(4);
    let app = h.state_mut();
    let t = app.table().unwrap();
    assert_eq!(app.sorted.get(&t), Some(&true));
    h.get_by_label_contains(tr("Sorted"));
}

/// A step's name in the UI language.
fn step(id: u16) -> &'static str {
    workspace::step_label(id).unwrap()
}

/// The search field of the step palette (right column of the workspace).
fn palette_search<'a>(h: &'a Harness<'_, App>) -> egui_kittest::Node<'a> {
    h.get_by_label(workspace::tw("Find Step"))
}

/// Adds a script built from calculation sources to the engine.
fn add_script(h: &mut Harness<'_, App>, id: u32, name: &str, steps: &[(u16, &str, &str)]) {
    let app = h.state_mut();
    let d = app.doc.as_ref().unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let calc = |s: &str| (!s.is_empty()).then(|| names.compile(s).unwrap());
    let steps = steps
        .iter()
        .map(|(sid, a, b)| {
            let mut st = Step::new(*sid);
            match &mut st.params {
                StepParams::SetVariable { name, value, .. } => {
                    *name = a.to_string();
                    *value = calc(b);
                }
                StepParams::Pause(d) | StepParams::Condition(d) | StepParams::ExitScript(d) => {
                    *d = calc(a)
                }
                StepParams::ShowCustomDialog {
                    title,
                    message,
                    buttons,
                    ..
                } => {
                    *title = calc(a);
                    *message = calc(b);
                    *buttons = ["\"OK\"", "\"Cancel\""]
                        .iter()
                        .map(|l| fmp12::scripts::DialogButton {
                            label: calc(l),
                            commit: true,
                        })
                        .collect();
                }
                _ => {}
            }
            st
        })
        .collect();
    app.engine
        .as_mut()
        .unwrap()
        .scripts
        .push(fmp12::scripts::Script {
            id,
            name: name.into(),
            options: 0,
            steps,
        });
}

fn global(h: &Harness<'_, App>, name: &str) -> Option<String> {
    let g = &h.state().engine.as_ref()?.session.globals;
    g.get(&(name.into(), 1)).map(|v| v.to_text())
}

/// Scripts menu › script: a custom dialog waits for a click, then a pause
/// waits for Continue, then a timed pause ends by itself.
#[test]
fn dialog_and_pause_wait_for_the_user() {
    let Some(mut h) = harness("Tasks") else {
        return;
    };
    h.run_steps(3);
    add_script(
        &mut h,
        900,
        "Ask and wait",
        &[
            (
                id::SHOW_CUSTOM_DIALOG,
                "\"Question\"",
                "\"Continue the test?\"",
            ),
            (id::SET_VARIABLE, "$$choice", "Get ( LastMessageChoice )"),
            (id::PAUSE_RESUME, "", ""),
            (id::SET_VARIABLE, "$$after", "1"),
            (id::PAUSE_RESUME, "1", ""),
            (id::SET_VARIABLE, "$$timed", "1"),
        ],
    );
    h.get_by_label(tr("Scripts")).click();
    h.run_steps(2);
    shot(&mut h, "20_scripts_menu");
    h.get_by_label("Ask and wait").click();
    h.run_steps(3);
    shot(&mut h, "21_custom_dialog");
    assert!(h.state().active.is_some(), "dialog does not wait");
    assert_eq!(global(&h, "$$choice"), None);
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert_eq!(global(&h, "$$choice").as_deref(), Some("2"));
    assert!(matches!(
        h.state().active.as_ref().map(|a| &a.wait),
        Some(script::Suspend::Pause(None))
    ));
    shot(&mut h, "22_paused");
    h.get_by_label(tr("Continue")).click();
    h.run_steps(3);
    assert_eq!(global(&h, "$$after").as_deref(), Some("1"));
    // The timed pause (1 s) ends by itself.
    assert_eq!(global(&h, "$$timed"), None);
    for _ in 0..40 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(global(&h, "$$timed").as_deref(), Some("1"));
    assert!(h.state().active.is_none());
}
/// SCR-21 v1.2 §2.3.2 (D07, D08): inputs `$v1` (password), a text field
/// standing for `sC`, `$$g3`, preloaded with their targets' values. « OK »
/// sets them all, the password in clear; « Annuler » sets none. The
/// password shows bullets and gives accessibility no text.
#[test]
fn custom_dialog_variable_targets_and_password() {
    use fmp12::scripts::{DialogButton, DialogInput, FieldRef, Target};
    let d07 = ("OK", ["pw1", "c1", "g1"], "1|pw1|c1|g1|0");
    let d08 = ("Annuler", ["pw2", "c2", "g2"], "2||sC-before|g3-before|0");
    for (click, typed, want) in [d07, d08] {
        let Some(mut h) = harness("Tasks") else {
            return;
        };
        h.run_steps(3);
        add_script(
            &mut h,
            904,
            "Ask secret",
            &[
                (id::SET_VARIABLE, "$$g3", "\"g3-before\""),
                (id::SHOW_CUSTOM_DIALOG, "\"Q\"", ""),
                (id::SET_VARIABLE, "$$err", "Get ( LastError )"),
                (
                    id::SET_VARIABLE,
                    "$$out",
                    "Get ( LastMessageChoice ) & \"|\" & $v1",
                ),
            ],
        );
        // The field `sC`: Description of the current record.
        let (t, r, notes) = {
            let app = h.state_mut();
            if app.current_record().is_none() {
                app.new_record();
            }
            let r = app.current_record().unwrap();
            let t = app.table().unwrap();
            let d = app.doc.as_mut().unwrap();
            let to = (d.layouts[app.layout].table_occurrence & 0xFFF) as u32;
            let tab = d.db.tables.iter_mut().find(|x| x.id == t).unwrap();
            let f = tab.field_by_name("Description").unwrap().id;
            tab.records[r].values.insert(f, "sC-before".into());
            (t, r, (to, f))
        };
        {
            let app = h.state_mut();
            let d = app.doc.as_ref().unwrap();
            let names = script::text::Names {
                db: &d.db,
                scripts: &[],
            };
            let calc = |s: &str| Some(names.compile(s).unwrap());
            let steps = &mut app
                .engine
                .as_mut()
                .unwrap()
                .scripts
                .last_mut()
                .unwrap()
                .steps;
            let StepParams::ShowCustomDialog {
                buttons, inputs, ..
            } = &mut steps[1].params
            else {
                panic!("not a dialog")
            };
            *buttons = vec![
                DialogButton {
                    label: calc("\"OK\""),
                    commit: true,
                },
                DialogButton {
                    label: calc("\"Annuler\""),
                    commit: false,
                },
                DialogButton {
                    label: None,
                    commit: false,
                },
            ];
            *inputs = [
                DialogInput {
                    target: Target::Variable("$v1".into()),
                    label: calc("\"Password\""),
                    password: true,
                },
                DialogInput {
                    target: Target::Field(FieldRef {
                        to: notes.0,
                        field: notes.1,
                        repetition: 1,
                    }),
                    label: calc("\"Field sC\""),
                    password: false,
                },
                DialogInput {
                    target: Target::Variable("$$g3".into()),
                    label: calc("\"Global g3\""),
                    password: false,
                },
            ];
        }
        h.get_by_label(tr("Scripts")).click();
        h.run_steps(2);
        h.get_by_label("Ask secret").click();
        h.run_steps(3);
        // Stacked 1→3, each under its label; button 1 rightmost, no
        // empty button 3.
        let y = |h: &Harness<'_, App>, l: &str| h.get_all_by_label(l).next().unwrap().rect().top();
        assert!(y(&h, "Password") < y(&h, "Field sC"));
        assert!(y(&h, "Field sC") < y(&h, "Global g3"));
        let x = |h: &Harness<'_, App>, l: &str| h.get_by_label(l).rect().left();
        assert!(x(&h, "OK") > x(&h, "Annuler"));
        assert_eq!(
            h.state().active.as_ref().unwrap().inputs,
            ["", "sC-before", "g3-before"],
            "each input shows its target's value"
        );
        for (label, text) in ["Password", "Field sC", "Global g3"].iter().zip(typed) {
            // The box, drawn after its label.
            h.get_all_by_label(label).last().unwrap().click();
            h.run_steps(1);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.get_all_by_label(label).last().unwrap().type_text(text);
            h.run_steps(2);
        }
        assert_eq!(h.state().active.as_ref().unwrap().inputs, typed);
        // The password: bullets drawn, no value for accessibility, and
        // no node shows its text.
        // (The box: drawn after its label.)
        let pw = h.get_all_by_label("Password").last().unwrap();
        assert_eq!(pw.accesskit_node().value(), None);
        let shows = |h: &Harness<'_, App>, t: &str| {
            h.query_all_by_value(t).next().is_some() || h.query_by_label_contains(t).is_some()
        };
        assert!(!shows(&h, typed[0]), "the password is exposed");
        shot(&mut h, "21_custom_dialog_password");
        h.get_by_label(click).click();
        h.run_steps(3);
        assert!(h.state().active.is_none());
        let db = &h.state().doc.as_ref().unwrap().db;
        let got = format!(
            "{}|{}|{}|{}",
            global(&h, "$$out").unwrap(),
            db.value(t, r, notes.1).to_text(),
            global(&h, "$$g3").unwrap(),
            global(&h, "$$err").unwrap(),
        );
        assert_eq!(got, want);
    }
}

/// Book A9: Esc halts an endless loop and a pause while Allow User Abort
/// is on (Ctrl+. too); with it off, Esc does nothing.
#[test]
fn esc_halts_a_running_script() {
    let Some(mut h) = harness("Tasks") else {
        return;
    };
    h.run_steps(3);
    let endless = [(id::LOOP, "", ""), (id::END_LOOP, "", "")];
    add_script(&mut h, 901, "Endless", &endless);
    add_script(&mut h, 902, "Waits", &[(id::PAUSE_RESUME, "", "")]);
    let locked = [(id::ALLOW_USER_ABORT, "", ""), endless[0], endless[1]];
    add_script(&mut h, 903, "Locked", &locked);
    if let Some(s) = h.state_mut().engine.as_mut().unwrap().scripts.last_mut() {
        s.steps[0].params = StepParams::Switch(false);
    }
    let start = |h: &mut Harness<'_, App>, name: &str| {
        h.get_by_label(tr("Scripts")).click();
        h.run_steps(2);
        h.get_by_label(name).click();
        h.run_steps(3);
        assert!(h.state().active.is_some(), "{name} does not run");
    };
    start(&mut h, "Endless");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().active.is_none(), "Esc does not halt the loop");
    assert_eq!(h.state().error, None);
    start(&mut h, "Waits");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Period);
    h.run_steps(2);
    assert!(h.state().active.is_none(), "Ctrl+. does not halt the pause");
    start(&mut h, "Locked");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().active.is_some(), "Esc halted with user abort off");
    // Stopped for the next tests the way the debugger halts.
    let now = 0.0;
    h.state_mut().answer(script::Answer::Cancel, now);
    assert!(h.state().active.is_none());
}

/// A9 review: a busy script locks the window (no menu, no typing) and a
/// long pre-trigger still runs to its end, its False cancelling the event.
#[test]
fn busy_script_locks_the_window_and_long_pre_triggers_finish() {
    let Some(mut h) = harness("Tasks") else {
        return;
    };
    h.run_steps(3);
    let long = [
        (id::LOOP, "", ""),
        (id::SET_VARIABLE, "$i", "$i + 1"),
        (id::EXIT_LOOP_IF, "$i > 8000", ""),
        (id::END_LOOP, "", ""),
        (id::EXIT_SCRIPT, "False", ""),
    ];
    add_script(&mut h, 904, "Long", &long);
    let t = fmp12::triggers::Trigger {
        event: 0,
        script: 904,
        modes: 0,
        parameter: None,
    };
    assert!(
        !h.state_mut().run_pre(Some(t), Default::default()),
        "a pre-trigger past BUSY_STEPS lets the event happen"
    );
    assert!(h.state().active.is_none());
    let endless = [(id::LOOP, "", ""), (id::END_LOOP, "", "")];
    add_script(&mut h, 905, "Endless", &endless);
    h.get_by_label(tr("Scripts")).click();
    h.run_steps(2);
    h.get_by_label("Endless").click();
    h.run_steps(3);
    assert!(h.state().active.is_some());
    h.get_by_label(tr("Records")).click();
    h.run_steps(2);
    assert!(
        h.query_by_label(tr("Delete All Records…")).is_none(),
        "the Records menu opens while a script runs"
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().active.is_none());
}

/// New records, Tools › Data Viewer watching them, then Preview.
#[test]
fn data_viewer_and_preview() {
    let Some(mut h) = harness("Tasks") else {
        return;
    };
    h.run_steps(3);
    for _ in 0..3 {
        h.get_by_label(tr("New Record")).click();
        h.run_steps(2);
    }
    // Type a task on the current (last) record.
    let task = |h: &Harness<'_, App>| {
        // The last row: Task List offers List view only (Layout Setup).
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .rfind(|n| n.rect().left() < 100.0 && below_toolbar(n))
            .unwrap()
            .rect()
            .center()
    };
    let at = task(&h);
    h.hover_at(at);
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(2);
    h.event(egui::Event::Text("Write the report".into()));
    h.run_steps(2);
    h.get_by_label(tr("Tools")).click();
    h.run_steps(2);
    h.get_by_label(tr("Data Viewer")).click();
    h.run_steps(4);
    for expr in [
        "Get ( FoundCount )",
        "Get ( RecordNumber )",
        "Upper ( \"abc\" ) & ¶ & 2",
    ] {
        // VIS-60: « + » asks for the expression.
        h.get_by_label(debugger::t("Add Expression")).click();
        h.run_steps(2);
        watch_input(&h).focus();
        h.run_steps(1);
        watch_input(&h).type_text(expr);
        h.run_steps(1);
        h.get_all_by_label("OK").last().unwrap().click();
        h.run_steps(2);
    }
    h.run_steps(4);
    shot(&mut h, "30_data_viewer");
    assert_eq!(h.state().watches.len(), 3);
    // Get ( FoundCount ) and Get ( RecordNumber ): the window's 3 records,
    // the cells named after their column, the value as their value.
    let dv = data_viewer(&h);
    assert_eq!(
        dv.get_all(egui_kittest::kittest::by().value("3")).count(),
        2
    );
    h.get_by_label_contains(&format!("{} (", tr("Total")));
    h.get(egui_kittest::kittest::by().value("ABC\u{b6}2"));

    h.get_by_label(tr("Preview")).click();
    h.run_steps(3);
    shot(&mut h, "31_preview");
    assert_eq!(h.state().mode(), Mode::Preview);
    // APP-01 §2.2: the layout bar's Exit Preview.
    h.get_by_label(tr("Exit Preview"));
}
/// The expression field of the Data Viewer's Edit Expression dialog.
fn watch_input<'a>(h: &'a Harness<'_, App>) -> egui_kittest::Node<'a> {
    h.get_all_by_label(debugger::t("Expression:"))
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::TextInput)
        .unwrap()
}

fn data_viewer<'a>(h: &'a Harness<'_, App>) -> egui_kittest::Node<'a> {
    h.get_all_by_role(egui::accesskit::Role::Window)
        .find(|w| w.accesskit_node().label().as_deref() == Some(tr("Data Viewer")))
        .unwrap()
}

/// Clients (Id, Name) and Invoices (ClientId, ClientName looked up from
/// Clients::Name, Size from the value list S/M/L with a custom message),
/// built with the schema editor; the Invoices layout shows its three
/// fields side by side. Opened on that layout.
pub(crate) fn shop_app() -> App {
    use fmp12::schema::{DataType, Lookup, NoMatch};
    use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
    use fmp12::valuelists::Source;
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let c = db.tables[0].id;
    let num = |n: &str| FieldSpec::new(n, DataType::Number);
    let id = db.add_field(&mut file, c, &num("Id")).unwrap();
    let name = FieldSpec::new("Name", DataType::Text);
    let name = db.add_field(&mut file, c, &name).unwrap();
    let i = db.add_table(&mut file, "Invoices").unwrap();
    let cid = db.add_field(&mut file, i, &num("ClientId")).unwrap();
    let to = |db: &Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (cto, ito) = (to(&db, "Clients"), to(&db, "Invoices"));
    db.add_relationship(&mut file, &RelationshipSpec::equal(cto, id, ito, cid))
        .unwrap();
    let mut l = FieldSpec::new("ClientName", DataType::Text);
    l.auto_enter.lookup = Some(Lookup {
        context: ito,
        from: cto,
        field: name,
        no_match: NoMatch::DontCopy,
        copy_empty: false,
    });
    let cname = db.add_field(&mut file, i, &l).unwrap();
    let sizes = Source::Custom("S\rM\rL".into());
    let sizes = db.add_value_list(&mut file, "Sizes", &sizes).unwrap();
    let mut size = FieldSpec::new("Size", DataType::Text);
    size.validation.value_list = Some(sizes);
    size.validation.message = Some("\"Pick S, M or L\"".into());
    let size = db.add_field(&mut file, i, &size).unwrap();
    for (k, n) in [("1", "Ada"), ("2", "Bob")] {
        let r = db.new_record(c).unwrap();
        db.set_values(c, r, &[(id, k.into()), (name, n.into())]);
    }
    let r = db.new_record(i).unwrap();
    db.set_values(i, r, &[(cid, "1".into()), (size, "M".into())]);
    let file = fmp12::File::from_bytes(db.save(&file).unwrap()).unwrap();
    let mut layouts = fmp12::layouts::layouts(&file).unwrap();
    let lay = layouts.iter_mut().find(|l| l.name == "Invoices").unwrap();
    let top = lay.parts.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    for (n, f) in [cid, cname, size].into_iter().enumerate() {
        let left = 10.0 + 130.0 * n as f64;
        lay.objects.push(fmp12::layouts::LayoutObject {
            id: 100 + n as u64,
            kind: 1,
            bounds: fmp12::layouts::Bounds {
                top,
                left,
                bottom: top + 22.0,
                right: left + 120.0,
            },
            field: Some((0x104000 | ito as u64, f as u64, 1)),
            // LAY-02 v1.13: placed with the defaults (Tab).
            field_flags: fmp12::layouts::field_flags::FO_DEFAULT,
            ..Default::default()
        });
    }
    let bytes = fmp12::save::save_layouts(&file, &layouts).unwrap();
    let mut app = App::default();
    app.open("Shop".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Invoices").unwrap();
    app
}

/// A new English file (M-D-Y, 12-hour) whose table Dates holds D (date),
/// TS (timestamp) and T (time), shown by objects 100–102 with the default
/// formats (« as entered »); one record `1/2/2003` (2 January),
/// `1/31/2024 10:00 AM`, `8:30:00 AM`.
fn dates_app() -> (App, u32, [u32; 3]) {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Dates").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    let mut ids = [0; 3];
    for (i, (n, dt)) in [
        ("D", DataType::Date),
        ("TS", DataType::Timestamp),
        ("T", DataType::Time),
    ]
    .into_iter()
    .enumerate()
    {
        ids[i] = db.add_field(&mut file, t, &FieldSpec::new(n, dt)).unwrap();
    }
    let r = db.new_record(t).unwrap();
    let vals = ["1/2/2003", "1/31/2024 10:00 AM", "8:30:00 AM"];
    let vals: Vec<(u32, String)> = ids.iter().zip(vals).map(|(f, v)| (*f, v.into())).collect();
    db.set_values(t, r, &vals);
    let to = db
        .occurrences
        .iter()
        .find(|o| o.name == "Dates")
        .unwrap()
        .id;
    let file = fmp12::File::from_bytes(db.save(&file).unwrap()).unwrap();
    let mut layouts = fmp12::layouts::layouts(&file).unwrap();
    let lay = layouts.iter_mut().find(|l| l.name == "Dates").unwrap();
    let top = lay.parts.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    for (n, f) in ids.into_iter().enumerate() {
        let left = 10.0 + 200.0 * n as f64;
        lay.objects.push(fmp12::layouts::LayoutObject {
            id: 100 + n as u64,
            kind: 1,
            bounds: fmp12::layouts::Bounds {
                top,
                left,
                bottom: top + 22.0,
                right: left + 190.0,
            },
            field: Some((0x104000 | to as u64, f as u64, 1)),
            format: Some(fmp12::formats::Format::new_default()),
            field_flags: fmp12::layouts::field_flags::FO_DEFAULT,
            ..Default::default()
        });
    }
    let bytes = fmp12::save::save_layouts(&file, &layouts).unwrap();
    let mut app = App::default();
    app.open("Dates".into(), bytes);
    // (a new file is French: the English form, as the analyst's `n10`)
    app.doc.as_mut().unwrap().db.locale = fmp12::schema::Locale::default();
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Dates").unwrap();
    (app, t, ids)
}

/// A file dropped by the system (tests).
#[derive(Debug)]
struct Dropped(std::path::PathBuf, Vec<u8>);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.1.clone())
    }
}

/// Book p.237: a file dropped onto a container field in Browse mode goes
/// into it; dropped elsewhere it is opened, as before.
#[test]
fn drop_file_on_container_inserts_it() {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Docs").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    let c = FieldSpec::new("C", DataType::Container);
    let c = db.add_field(&mut file, t, &c).unwrap();
    db.new_record(t).unwrap();
    let to = db.occurrences.iter().find(|o| o.name == "Docs").unwrap().id;
    let file = fmp12::File::from_bytes(db.save(&file).unwrap()).unwrap();
    let mut layouts = fmp12::layouts::layouts(&file).unwrap();
    let lay = layouts.iter_mut().find(|l| l.name == "Docs").unwrap();
    let top = lay.parts.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    lay.objects.push(fmp12::layouts::LayoutObject {
        id: 100,
        kind: 1,
        bounds: fmp12::layouts::Bounds {
            top,
            left: 10.0,
            bottom: top + 100.0,
            right: 210.0,
        },
        field: Some((0x104000 | to as u64, c as u64, 1)),
        ..Default::default()
    });
    let bytes = fmp12::save::save_layouts(&file, &layouts).unwrap();
    let mut app = App::default();
    app.open("Docs".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Docs").unwrap();
    let mut h = harness_for(app);
    h.run_steps(3);
    let shown = container::shown(&h.ctx);
    let (r, _) = shown.first().copied().expect("the container is drawn");
    let file = || -> egui::DroppedFileHandle {
        std::sync::Arc::new(Dropped("note.txt".into(), b"hello".to_vec()))
    };
    let value = |h: &Harness<'_, App>| h.state().doc.as_ref().unwrap().db.value_rep(t, 0, c, 1);
    // Elsewhere: handed back, to be opened as before; the field untouched.
    // (Opening it here would show the new window in this same harness.)
    h.hover_at(r.right_bottom() + egui::vec2(50.0, 50.0));
    h.run_steps(1);
    let ctx = h.ctx.clone();
    assert_eq!(h.state_mut().drop_on_container(&ctx, vec![file()]).len(), 1);
    assert!(value(&h).is_empty());
    // On the container: inserted, through the frame's dropped files.
    h.hover_at(r.center());
    h.run_steps(1);
    h.input_mut().dropped_files.push(file());
    h.run_steps(2);
    match value(&h) {
        calc::Value::Container(x) => {
            assert_eq!(x.name, "note.txt");
            assert_eq!(x.data, b"hello");
        }
        v => panic!("{v:?}"),
    }
    assert!(h.state().dirty);
    assert!(h.state().others.is_empty());
}

/// LAY-03 v1.12 §2.11.2 V64, V66: under the system's settings (French,
/// D-M-Y) in an M-D-Y file the edit box shows the system's form; left
/// unchanged the stored text stays; typed text is read in the system's
/// form and stored in the file's. A timestamp typed without a time is
/// refused: the alert's OK keeps the text in the active field, « Revert
/// Field » gives the value back and leaves it.
#[test]
fn date_entry_in_the_system_form_and_refusal() {
    let (app, t, [d, ts, tm]) = dates_app();
    let mut h = harness_for(app);
    calc::functions::set_use_system_formats(true);
    h.run_steps(3);
    let stored = |h: &Harness<'_, App>, f: u32| {
        let db = &h.state().doc.as_ref().unwrap().db;
        db.stored_rep(t, 0, f, 1).unwrap_or_default().to_string()
    };
    let enter = |h: &mut Harness<'_, App>, o: u64| {
        h.ctx.data_mut(|x| x.insert_temp(objects::focus_id(), o));
        h.run_steps(3);
    };
    let editor = |h: &Harness<'_, App>| {
        let f = toolbar::last_focus(&h.ctx).unwrap();
        assert!(h.ctx.memory(|m| m.has_focus(f.id)), "not in a field");
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .filter(below_toolbar)
            .find(|n| n.accesskit_node().is_focused())
            .and_then(|n| n.accesskit_node().value())
            .unwrap_or_default()
    };
    // V66: the system's form; left unchanged, nothing written.
    for (o, f, shown, raw) in [
        (100, d, "02/01/2003", "1/2/2003"),
        (101, ts, "31/01/2024 10:00", "1/31/2024 10:00 AM"),
        (102, tm, "08:30", "8:30:00 AM"),
    ] {
        enter(&mut h, o);
        assert_eq!(editor(&h), shown);
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        assert_eq!(stored(&h, f), raw);
    }
    // Typed in the system's form, stored in the file's.
    enter(&mut h, 100);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("31/01/2024".into()));
    h.run_steps(2);
    assert_eq!(editor(&h), "31/01/2024");
    assert_eq!(
        stored(&h, d),
        "1/2/2003",
        "the record keeps its text while edited"
    );
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert_eq!(stored(&h, d), "1/31/2024");
    // V64: a timestamp without a time.
    let refuse = |h: &mut Harness<'_, App>| {
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        h.get_by_label_contains("25/12/2013 23:09:03");
    };
    enter(&mut h, 101);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("31/01/2024".into()));
    h.run_steps(2);
    refuse(&mut h);
    shot(&mut h, "lay03_refused_entry");
    assert_eq!(stored(&h, ts), "1/31/2024 10:00 AM");
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert_eq!(editor(&h), "31/01/2024");
    let id = toolbar::last_focus(&h.ctx).unwrap().id;
    let st = egui::TextEdit::load_state(&h.ctx, id).unwrap();
    assert_eq!(st.cursor.char_range().unwrap().primary.index.0, 10);
    // Leaving again asks again; « Revert Field » gives the value back.
    refuse(&mut h);
    h.get_by_label(tr("Revert Field")).click();
    h.run_steps(3);
    assert!(!h.ctx.memory(|m| m.has_focus(id)));
    assert_eq!(stored(&h, ts), "1/31/2024 10:00 AM");
    assert!(h.query_by_label_contains("25/12/2013").is_none());
    // Under the file's settings the edit box shows the stored text (V67).
    calc::functions::set_use_system_formats(false);
    enter(&mut h, 101);
    assert_eq!(editor(&h), "1/31/2024 10:00 AM");
    calc::functions::set_use_system_formats(true);
}

/// LAY-03 v1.13 V71, V72: in Table view, under the system's settings, a
/// timestamp typed without a time shows the same alert (515 × 152,
/// « Rétablir la rubrique » 117 × 22 at 23, « OK » 75 × 22 at 424); OK
/// keeps the text in the active cell, Rétablir gives the value back.
#[test]
fn table_view_refusal_alert() {
    let (app, t, [_, ts, _]) = dates_app();
    i18n::set_french(Some(true));
    let mut h = harness_for(app);
    // The app's font: the alert's width follows its text (V76).
    crate::fonts::install_ui_font(&h.ctx);
    calc::functions::set_use_system_formats(true);
    h.run_steps(3);
    let ts_msg = "La valeur de cette rubrique doit être un horodatage valable compris entre \
                  1 et 4000 et inclure une heure correcte au format “25/12/2013 23:09:03”.";
    let date = "La valeur de cette rubrique doit être une date valable comprise entre \
                l'an 1 et l'an 4000 au format “”.";
    h.state_mut().set_view(View::Table);
    h.run_steps(3);
    let stored = |h: &Harness<'_, App>| {
        let db = &h.state().doc.as_ref().unwrap().db;
        db.stored_rep(t, 0, ts, 1).unwrap_or_default().to_string()
    };
    let cell = |h: &Harness<'_, App>| {
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .filter(below_toolbar)
            .find(|n| n.accesskit_node().is_focused())
            .map(|n| n.accesskit_node().value().unwrap_or_default())
    };
    click_input(&mut h, 1);
    assert_eq!(
        cell(&h).as_deref(),
        Some("31/01/2024 10:00"),
        "the system's form"
    );
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("31/01/2024".into()));
    h.run_steps(2);
    let refuse = |h: &mut Harness<'_, App>| {
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        h.get_by_label_contains("25/12/2013 23:09:03");
    };
    refuse(&mut h);
    shot(&mut h, "lay03_table_refused_entry");
    assert_eq!(stored(&h), "1/31/2024 10:00 AM");
    let revert = h.get_by_label(tr("Revert Field")).rect();
    let ok = h.get_by_label("OK").rect();
    assert_eq!(revert.size(), egui::vec2(117.0, 22.0));
    assert_eq!(ok.size(), egui::vec2(75.0, 22.0));
    if cfg!(windows) {
        // The OK button's place follows the message width (Segoe UI).
        assert_eq!(ok.left() - revert.left(), 424.0 - 23.0);
    }
    assert_eq!(ok.top(), revert.top());
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert_eq!(cell(&h).as_deref(), Some("31/01/2024"));
    let id = h
        .ctx
        .memory(|m| m.focused())
        .expect("the cell stays active");
    let st = egui::TextEdit::load_state(&h.ctx, id).unwrap();
    assert_eq!(st.cursor.char_range().unwrap().primary.index.0, 10);
    // Leaving again asks again; Rétablir gives the value back.
    refuse(&mut h);
    h.get_by_label(tr("Revert Field")).click();
    h.run_steps(3);
    assert!(cell(&h).is_none(), "the cell is left");
    assert_eq!(stored(&h), "1/31/2024 10:00 AM");
    assert!(h.query_by_label_contains("25/12/2013").is_none());
    // V71, V76: in Segoe UI (the app's font on Windows) the messages wrap
    // after « … 1 et 4000 » and « … l'an 1 et l'an »: 515 × 152 for the
    // timestamp message, 506 × 152 for the date one; a short one keeps
    // the buttons apart. Other systems have no Segoe UI, so other widths.
    if cfg!(windows) {
        assert_eq!(crate::refused_alert_size(&h.ctx, ts_msg), [515.0, 152.0]);
        assert_eq!(crate::refused_alert_size(&h.ctx, date), [506.0, 152.0]);
    }
    assert_eq!(crate::refused_alert_size(&h.ctx, "Non."), [237.0, 152.0]);
}

/// Clicks the `n`-th text input from the left, selects its text and types `text`.
pub(crate) fn retype(h: &mut Harness<'_, App>, n: usize, text: &str) {
    click_input(h, n);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// Not the record number or Quick Find box of the status toolbar.
pub(crate) fn below_toolbar(n: &egui_kittest::Node<'_>) -> bool {
    n.rect().top() > 125.0
}

/// Clicks the `n`-th text input from the left.
pub(crate) fn click_input(h: &mut Harness<'_, App>, n: usize) {
    let mut inputs: Vec<egui::Pos2> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .filter(below_toolbar)
        .map(|i| i.rect().center())
        .collect();
    inputs.sort_by(|a, b| a.x.total_cmp(&b.x));
    let at = inputs[n];
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(2);
}

/// Typing a match field and leaving it runs the lookup; committing an
/// invalid value shows the field's custom validation message.
#[test]
fn field_commit_runs_lookups_and_validation() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    let looked_up = |h: &Harness<'_, App>| {
        let db = &h.state().doc.as_ref().unwrap().db;
        let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
        let f = t.field_by_name("ClientName").unwrap().id;
        db.value(t.id, 0, f).to_text()
    };
    assert_eq!(looked_up(&h), "Ada");
    // ClientId 1 → 2: Bob once the field is left.
    retype(&mut h, 0, "2");
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert_eq!(looked_up(&h), "Bob");
    shot(&mut h, "40_lookup");
    // Leaving the field again without a change does not look up.
    let db = &mut h.state_mut().doc.as_mut().unwrap().db;
    let t = db.tables.iter_mut().find(|t| t.name == "Invoices").unwrap();
    let f = t.field_by_name("ClientName").unwrap().id;
    t.records[0].values.insert(f, "kept".into());
    click_input(&mut h, 0);
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert_eq!(looked_up(&h), "kept");
    // Size XL is not in the value list: committing (New Record) fails
    // with the custom message, and no record is added.
    retype(&mut h, 2, "XL");
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    h.get_by_label(tr("New Record")).click();
    h.run_steps(3);
    shot(&mut h, "41_validation");
    let alert = h.state().alert.clone();
    assert_eq!(alert, Some(("Pick S, M or L".to_string(), true)));
    h.get_by_label("Pick S, M or L");
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    assert_eq!(t.records.len(), 1);
}

/// LAY-08 §2.6: a field's editor spans its text box (bounds − border −
/// padding) and holds one line box inside it.
#[test]
fn field_editor_is_the_text_box() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    let mut inputs: Vec<egui::Rect> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .filter(below_toolbar)
        .map(|i| i.rect())
        .collect();
    inputs.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let app = h.state();
    let d = app.doc.as_ref().unwrap();
    let lay = &d.layouts[app.layout];
    let theme = d.db.themes.iter().find(|t| t.number == lay.theme);
    let fields: Vec<_> = (100..103)
        .map(|id| lay.objects.iter().find(|o| o.id == id).unwrap())
        .collect();
    let at = |o: &fmp12::layouts::LayoutObject, origin: egui::Vec2| {
        let b = &o.bounds;
        let r = egui::Rect::from_min_max(
            egui::pos2(b.left as f32, b.top as f32),
            egui::pos2(b.right as f32, b.bottom as f32),
        )
        .translate(origin);
        let lk = look::resolve(theme, &fmp12::theme::ObjectStyle::parse(&o.style_raw));
        (display::text_box(&lk, o.kind, r), lk)
    };
    // The canvas origin, from the first field.
    let origin = inputs[0].min - at(fields[0], egui::Vec2::ZERO).0.min;
    for (o, input) in fields.iter().zip(&inputs) {
        let (tb, lk) = at(o, origin);
        assert!((input.left() - tb.left()).abs() < 0.01, "{input:?} {tb:?}");
        assert!(
            (input.right() - tb.right()).abs() < 0.01,
            "{input:?} {tb:?}"
        );
        let line = fmstore::pdf::LEADING as f32 * lk.font_size;
        assert!((input.height() - line).abs() < 0.01, "{input:?}");
        assert!(tb.expand(0.01).contains_rect(*input), "{input:?} {tb:?}");
    }
}

/// APP-04 in Browse mode: typing is one « Frappe » step that Ctrl+Z and
/// Edit › Undo take back (not egui's own undo too), Ctrl+Y redoes, and
/// Tab empties the field's history.
#[test]
fn field_undo_and_redo() {
    use fmstore::undo::Action;
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    let actions = |h: &Harness<'_, App>| h.state().edits.undo.next_actions();
    let fr = i18n::french();
    retype(&mut h, 0, "2");
    assert_eq!(invoices(&h, "ClientId"), ["2"]);
    assert_eq!(actions(&h), (Some(Action::Typing), None));
    let [undo, redo] = editing::undo_labels(actions(&h));
    let typing = if fr { "Annuler Frappe" } else { "Undo Typing" };
    assert_eq!(undo, (typing.to_string(), true));
    let none = if fr {
        "Impossible de rétablir"
    } else {
        "Can't Redo"
    };
    assert_eq!(redo, (none.to_string(), false));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["1"]);
    assert_eq!(actions(&h), (None, Some(Action::Typing)));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["2"]);
    // Edit › Undo Typing, the field keeping its history while the menu
    // is open.
    h.get_by_label(tr("Edit")).click();
    h.run_steps(2);
    assert_eq!(actions(&h).0, Some(Action::Typing), "menu open");
    h.get_by_label_contains(typing).click();
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["1"]);
    // Tab leaves the field: nothing to undo or redo any more.
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert_eq!(actions(&h), (None, None));
}

/// APP-04 §2.3.1: an Inspector change in Layout mode is one
/// « Formatage » step in Edit › Undo, and undoing it restores the value.
#[test]
fn inspector_change_undoes_as_format() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    h.state_mut().designer.as_mut().unwrap().select([100]);
    h.run_steps(2);
    h.get_by_label(tr("Position")).click();
    h.run_steps(2);
    let hidden = |h: &Harness<'_, App>| {
        let o = designer(h).layout.objects.iter().find(|o| o.id == 100);
        o.unwrap().options & fmp12::layouts::HIDE_WHEN_PRINTING != 0
    };
    assert!(!hidden(&h));
    h.get_by_label(tr("Hide when printing")).click();
    h.run_steps(2);
    assert!(hidden(&h));
    let format = if i18n::french() {
        "Annuler Formatage"
    } else {
        "Undo Format"
    };
    h.get_by_label(tr("Edit")).click();
    h.run_steps(2);
    h.get_by_label_contains(format).click();
    h.run_steps(2);
    assert!(!hidden(&h), "Undo restores the value");
}

/// Values of an Invoices field over the found set.
fn invoices(h: &Harness<'_, App>, field: &str) -> Vec<String> {
    let app = h.state();
    let db = &app.doc.as_ref().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    let f = t.field_by_name(field).unwrap().id;
    app.found
        .get(&t.id)
        .cloned()
        .unwrap_or_else(|| (0..t.records.len()).collect())
        .iter()
        .map(|&r| db.value(t.id, r, f).to_text())
        .collect()
}

fn menu(h: &mut Harness<'_, App>, top: &'static str, item: &'static str) {
    h.get_by_label(tr(top)).click();
    h.run_steps(2);
    h.get_by_label_contains(records::t(item)).click();
    h.run_steps(3);
}

/// Import (field mapping dialog), Find/Replace, Replace Field Contents,
/// Duplicate, Omit Multiple, Delete (All) with confirmations, Modify Last
/// Find and Export, driven through menus, shortcuts and dialogs.
#[test]
fn records_menu_and_m8_dialogs() {
    let t = records::t;
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    // Import: three invoices; ClientName is looked up while importing.
    h.state_mut().start_import(
        "new.csv".into(),
        b"ClientId,Size\r\n2,S\r\n1,L\r\n2,M\r\n".to_vec(),
    );
    h.run_steps(3);
    shot(&mut h, "m8_01_import_mapping");
    // The header row names the fields: matching names map both columns
    // (the options of the list header's drop-downs).
    h.get_by_label("Data list").click();
    h.run_steps(2);
    h.get_by_label(t("Don't import first record (contains field names)"))
        .click();
    h.run_steps(2);
    h.get_by_label("Arrange by list").click();
    h.run_steps(2);
    h.get_by_label(t("Matching names")).click();
    h.run_steps(2);
    // The dialog's Import button, below the mapping buttons of the same name.
    h.get_all_by_label(t("Import"))
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap()
        .click();
    h.run_steps(3);
    shot(&mut h, "m8_02_import_summary");
    assert_eq!(invoices(&h, "ClientName"), ["Bob", "Ada", "Bob"]);
    assert_eq!(invoices(&h, "Size"), ["S", "L", "M"]);
    h.get_by_label("OK").click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::J);
    h.run_steps(2);
    assert_eq!(invoices(&h, "Size").len(), 4);

    // Find/Replace (Ctrl+Shift+F): Replace All over the found set.
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::F,
    );
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Find what:"))
        .click();
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Find what:"))
        .type_text("bob");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Replace with:"))
        .click();
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Replace with:"))
        .type_text("Robert");
    h.run_steps(1);
    h.get_by_label(t("Find Next")).click();
    h.run_steps(2);
    shot(&mut h, "m8_03_find_replace");
    h.get_by_label(t("Replace All")).click();
    h.run_steps(2);
    // APP-12 v1.1 §2.5: Replace All asks first; OK replaces.
    assert_eq!(invoices(&h, "ClientName"), ["Ada", "Bob", "Ada", "Bob"]);
    h.get_by_label_contains("“bob”");
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert_eq!(
        invoices(&h, "ClientName"),
        ["Ada", "Robert", "Ada", "Robert"]
    );
    h.get_by_label_contains("2 occurrence");
    // Match case: "robert" no longer matches.
    h.get_by_label(t("Match case")).click();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Find what:"))
        .click();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Find what:"))
        .type_text("robert");
    h.run_steps(1);
    h.get_by_label(t("Find Next")).click();
    h.run_steps(2);
    // APP-12 v1.1 §2.5: no match shows nothing (the last status gone).
    assert!(h.query_by_label_contains("occurrence").is_none());
    assert!(h.state().messages.is_empty());
    h.state_mut().close_find();
    h.run_steps(2);

    // Replace Field Contents with serial numbers.
    menu(&mut h, "Records", "Replace Field Contents…");
    h.get_by_label(t("Replace with serial numbers:")).click();
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Initial value:"))
        .click();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Initial value:"))
        .type_text("10");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Increment by:"))
        .click();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Increment by:"))
        .type_text("5");
    h.run_steps(2);
    shot(&mut h, "m8_04_replace_field_contents");
    h.get_by_label(t("Replace")).click();
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["10", "15", "20", "25"]);

    // Duplicate (Ctrl+D): the copy follows the original (the record
    // Find Next went to).
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["10", "15", "15", "20", "25"]);
    // Omit Multiple (Ctrl+Shift+T): 2 records from the current one.
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::T,
    );
    h.run_steps(2);
    // VIS-50: « 1 » selected on opening. FND-05 v1.1 §2.6: digits only,
    // `-` and `a` refused (the selection kept).
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("omit"))
        .type_text("-a");
    h.run_steps(1);
    let omit_box = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("omit"))
            .value()
    };
    assert_eq!(omit_box(&h).as_deref(), Some("1"));
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("omit"))
        .type_text("2");
    h.run_steps(1);
    shot(&mut h, "m8_05_omit_multiple");
    h.get_by_label(t("Omit")).click();
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["10", "15", "25"]);
    // Delete Record (Ctrl+E) asks first; Cancel keeps it.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    shot(&mut h, "m8_06_delete_confirm");
    h.get_by_label(t("Cancel")).click();
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId").len(), 3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    h.get_by_label(t("Delete")).click();
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["10", "15"]);

    // Export Records: every field, CSV.
    menu(&mut h, "File", "Export Records…");
    h.get_by_label(t("Move All")).click();
    h.run_steps(2);
    shot(&mut h, "m8_07_export_order");
    let csv = String::from_utf8(h.state_mut().export_now().unwrap()).unwrap();
    assert_eq!(csv, "\"10\",\"Ada\",\"M\"\r\n\"15\",\"Robert\",\"S\"\r\n");

    // Delete All Records: the found set only.
    menu(&mut h, "Records", "Delete All Records…");
    h.get_by_label_contains("2 record");
    h.get_by_label(t("Delete All")).click();
    h.run_steps(2);
    assert!(invoices(&h, "ClientId").is_empty());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::J);
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["20", "15"]);

    // Modify Last Find (Ctrl+R): Find mode with the last requests.
    let size = {
        let db = &h.state().doc.as_ref().unwrap().db;
        let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
        t.field_by_name("Size").unwrap().id
    };
    h.state_mut().requests = vec![([(size, "M".to_string())].into(), false)];
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::R);
    h.run_steps(2);
    assert_eq!(h.state().mode(), Mode::Find);
    assert_eq!(h.state().request.get(&size).map(|s| s.as_str()), Some("M"));
    assert!(!h.state().dialogs_open());
}

/// The 14 charts of `fmp12/tests/fixtures/charts.fmp12` (a BaseCraft-made
/// file whose charts were made in FileMaker Pro 26) in Browse and Preview.
#[test]
fn charts_render() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/charts.fmp12"
    ))
    .unwrap();
    let mut app = App::default();
    app.open("charts".into(), bytes);
    let mut h = harness_for(app);
    h.run_steps(3);
    let charts = h.state().doc.as_ref().unwrap().layouts[0]
        .objects
        .iter()
        .filter(|o| o.chart.is_some())
        .count();
    assert_eq!(charts, 14);
    shot(&mut h, "ours_charts_browse");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    shot(&mut h, "ours_charts_preview");
}

/// Styled text objects (style runs, FORMAT.md §10) of a file made in
/// FileMaker Pro: `BASECRAFT_STYLED=<file>|<layout>` renders that layout
/// in Browse, Preview and Layout mode (`BASECRAFT_SHOTS`), to compare with
/// FileMaker's own rendering.
#[test]
fn styled_text_render() {
    let Some(spec) = std::env::var_os("BASECRAFT_STYLED") else {
        return;
    };
    let spec = spec.to_string_lossy().to_string();
    let (path, layout) = spec.split_once('|').unwrap();
    let mut app = App::default();
    app.open("styled".into(), std::fs::read(path).unwrap());
    let mut h = harness_for(app);
    h.run_steps(2);
    let doc = h.state().doc.as_ref().unwrap();
    let i = doc.layouts.iter().position(|l| l.name == layout);
    h.state_mut().layout = i.unwrap();
    h.state_mut().new_record();
    h.run_steps(3);
    shot(&mut h, "ours_styled_browse");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    shot(&mut h, "ours_styled_preview");
    h.state_mut().mode = Some(Mode::Browse);
    h.state_mut().enter_layout();
    h.run_steps(3);
    shot(&mut h, "ours_styled_layout");
}

/// A mouse drag on the layout canvas, from and to layout coordinates.
fn drag_canvas(h: &mut Harness<'_, App>, from: (f32, f32), to: (f32, f32)) {
    let o = h.state().designer.as_ref().unwrap().canvas_origin;
    let a = o + egui::vec2(from.0, from.1);
    let b = o + egui::vec2(to.0, to.1);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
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

fn designer<'a>(h: &'a Harness<'_, App>) -> &'a design::Designer {
    h.state().designer.as_ref().unwrap()
}

/// Layout mode driven like a user: Ctrl+L, a click on a field, the
/// Inspector tabs, arrow keys, Ctrl+D, undo, the Arrange, Insert and
/// Layouts menus, the tab control tool on the canvas, then "Save" on
/// leaving; the edits reach the file. Screenshots `l01`… with
/// `BASECRAFT_SHOTS`.
#[test]
fn layout_mode_flow() {
    let Some(mut h) = harness("Contacts") else {
        return;
    };
    h.run_steps(4);
    let list = h
        .state()
        .doc
        .as_ref()
        .unwrap()
        .layouts
        .iter()
        .position(|l| l.name == "Contact List")
        .unwrap();
    h.state_mut().layout = list;
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    assert!(h.state().designer.is_some(), "Ctrl+L enters Layout mode");
    shot(&mut h, "l01_layout_mode");

    // Click field 9 (Last Name, 366–632 × 112–156) on the canvas.
    drag_canvas(&mut h, (400.0, 130.0), (400.0, 130.0));
    assert_eq!(designer(&h).selection(), [9]);
    let bounds = |h: &Harness<'_, App>, id: u64| {
        let ds = designer(h);
        ds.layout
            .objects
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .bounds
            .clone()
    };
    // Arrow keys nudge by 1 point.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(bounds(&h, 9).left, 367.0);
    // APP-04: consecutive moves are one « Déplacer » step.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(bounds(&h, 9).left, 368.0);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(bounds(&h, 9).left, 366.0);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    h.run_steps(2);
    assert_eq!(bounds(&h, 9).left, 368.0);
    // Inspector tabs.
    for tab in ["Styles", "Appearance", "Data", "Position"] {
        h.get_by_label(crate::design::panes::t(tab)).click();
        h.run_steps(2);
        shot(&mut h, &format!("l02_inspector_{}", tab.to_lowercase()));
    }
    // Ctrl+D duplicates, Ctrl+Z takes it back.
    let n = designer(&h).layout.objects.len();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    h.run_steps(2);
    assert_eq!(designer(&h).layout.objects.len(), n + 1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(designer(&h).layout.objects.len(), n);

    // Arrange › Group on fields 8 and 9.
    h.state_mut().designer.as_mut().unwrap().select([8, 9]);
    h.run_steps(1);
    h.get_by_label(tr("Arrange")).click();
    h.run_steps(2);
    shot(&mut h, "l03_arrange_menu");
    // Arrange also has Ungroup, Add to Group… (APP-01).
    h.get_all_by_label_contains(tr("Group"))
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with(tr("Group")))
        })
        .unwrap()
        .click();
    h.run_steps(2);
    let g = designer(&h).selection()[0];
    let kind = |h: &Harness<'_, App>, id: u64| {
        designer(h)
            .layout
            .objects
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .kind
    };
    assert_eq!(kind(&h, g), 8);

    // Insert › Part…: a footer.
    h.get_by_label(tr("Insert")).click();
    h.run_steps(2);
    h.get_by_label(tr("Part…")).click();
    h.run_steps(6);
    h.run_steps(2);
    h.get_by_label(design::part_name(7)).click();
    h.run_steps(1);
    shot(&mut h, "l04_part_dialog");
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert!(designer(&h).layout.parts.iter().any(|p| p.kind == 7));

    // The tab control tool, dragged on the canvas, then its setup dialog.
    h.get_by_label(tr("Tab control tool")).click();
    h.run_steps(1);
    drag_canvas(&mut h, (150.0, 172.0), (450.0, 232.0));
    h.run_steps(4);
    shot(&mut h, "l05_tab_dialog");
    // APP-09: the list starts empty (OK greyed); one tab, then OK.
    h.state_mut()
        .designer
        .as_mut()
        .unwrap()
        .controls
        .tabs
        .as_mut()
        .unwrap()
        .name = "Tab 1".into();
    h.run_steps(1);
    h.get_by_label(design::controls_ui::t("Create")).click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let tc = designer(&h).selection()[0];
    assert_eq!(kind(&h, tc), 11);
    shot(&mut h, "l06_tab_control");

    // Leave the layout: "Save" copies the edits into the document.
    h.get_by_label(tr("Exit Layout")).click();
    h.run_steps(6);
    shot(&mut h, "l07_save_question");
    h.get_by_label(tr("Save")).click();
    h.run_steps(3);
    assert!(h.state().designer.is_none());
    let d = h.state().doc.as_ref().unwrap();
    let bytes = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
    let f = fmp12::File::from_bytes(bytes).unwrap();
    let back = fmp12::layouts::layouts(&f).unwrap();
    let l = back.iter().find(|l| l.name == "Contact List").unwrap();
    assert!(l.objects.iter().any(|o| o.kind == 11));
    assert!(l.objects.iter().any(|o| o.kind == 8));
    assert!(l.parts.iter().any(|p| p.kind == 7));
    shot(&mut h, "l08_browse_after");

    // Layouts › New Layout/Report…: written to the file, then opened.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    // The layout history survived Browse mode (APP-04 §2.3): the tab
    // control drawn last is still « Nouveau ».
    let ds = h.state_mut().designer.as_mut().unwrap();
    assert_eq!(ds.undo_steps().0, Some(fmstore::undo::Action::New));
    h.get_by_label(tr("Layouts")).click();
    h.run_steps(2);
    // Its shortcut is Ctrl+N (APP-01 annex C).
    h.get_by_label_contains(tr("New Layout/Report…")).click();
    h.run_steps(1);
    h.run_steps(5);
    shot(&mut h, "l09_new_layout");
    let before = h.state().doc.as_ref().unwrap().layouts.len();
    h.get_by_label(tr("Finish")).click();
    h.run_steps(3);
    let d = h.state().doc.as_ref().unwrap();
    assert_eq!(d.layouts.len(), before + 1);
    let name = designer(&h).layout.name.clone();
    assert!(
        fmp12::layouts::layouts(&d.file)
            .unwrap()
            .iter()
            .any(|l| l.name == name)
    );
    shot(&mut h, "l10_new_layout_open");
}

/// Book p.92: Records › Relookup Field Contents with ClientId active
/// asks first, then copies the client's name again into the found set.
#[test]
fn relookup_menu_looks_up_again() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    {
        let db = &mut h.state_mut().doc.as_mut().unwrap().db;
        let t = db.tables.iter_mut().find(|t| t.name == "Invoices").unwrap();
        let f = t.field_by_name("ClientName").unwrap().id;
        t.records[0].values.insert(f, "kept".into());
    }
    click_input(&mut h, 0);
    menu5(&mut h, "Records", "Relookup Field Contents");
    // Nothing yet: the confirmation is up.
    assert_eq!(invoices(&h, "ClientName"), ["kept"]);
    h.get_all_by_label("OK").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(invoices(&h, "ClientName"), ["Ada"]);
    assert!(h.state().dirty);
}

/// Clicks a top menu, then an item whose label contains `item`.
fn menu5(h: &mut Harness<'_, App>, top: &'static str, item: &str) {
    h.get_by_label(tr(top)).click();
    h.run_steps(2);
    h.get_by_label_contains(item).click();
    h.run_steps(3);
}

/// Shop on the Clients layout (Ada, Bob): (table, Name field).
fn clients(h: &mut Harness<'_, App>) -> (u32, u32) {
    let app = h.state_mut();
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Clients").unwrap();
    let t = app.table().unwrap();
    let d = app.doc.as_ref().unwrap();
    let name = d.db.table(t).unwrap().field_by_name("Name").unwrap().id;
    (t, name)
}

fn client_names(h: &mut Harness<'_, App>) -> Vec<String> {
    let app = h.state_mut();
    let t = app.table().unwrap();
    let found = app.found(t).clone();
    let d = app.doc.as_ref().unwrap();
    let f = d.db.table(t).unwrap().field_by_name("Name").unwrap().id;
    found
        .iter()
        .map(|&r| d.db.value(t, r, f).to_text())
        .collect()
}

/// Records › Sort Records… (descending by Name), Unsort, Go to Record…,
/// Saved Finds, Revert Record…; View › View as Table, Zoom In / Out.
#[test]
fn records_and_view_menus_m5() {
    let t = browse::t;
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    let (tbl, name) = clients(&mut h);
    h.run_steps(2);
    menu5(&mut h, "Records", t("Sort Records…"));
    assert!(h.state().m5.sort.is_some());
    shot(&mut h, "m5_01_sort_dialog");
    h.get_all_by_label("Name").last().unwrap().click();
    h.run_steps(2);
    h.get_by_label(t("Descending order")).click();
    h.run_steps(1);
    h.get_by_label(t("Move")).click();
    h.run_steps(2);
    h.get_by_label(t("Keep records in sorted order")).click();
    h.run_steps(1);
    // The dialog's Sort button, below the status toolbar's.
    h.get_all_by_label(t("Sort"))
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap()
        .click();
    h.run_steps(3);
    assert_eq!(client_names(&mut h), ["Bob", "Ada"]);
    assert_eq!(h.state().sorted.get(&tbl), Some(&true));
    // APP-01: Records › Unsort.
    menu5(&mut h, "Records", t("Unsort"));
    assert_eq!(client_names(&mut h), ["Ada", "Bob"]);

    // Go to Record › Go to… 2 (APP-01).
    h.get_by_label(tr("Records")).click();
    h.run_steps(2);
    h.get_by_label("Go to Record").click();
    h.run_steps(2);
    h.get_by_label("Go to…").click();
    h.run_steps(3);
    // VIS-49: the box holds the current record's number, selected.
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, t("Go to record"))
        .type_text("2");
    h.run_steps(1);
    h.get_by_label(t("OK")).click();
    h.run_steps(3);
    assert_eq!(h.state().current.get(&tbl), Some(&1));

    // Saved Finds: a find for Bob, saved, run again after Show All.
    {
        let app = h.state_mut();
        app.requests = vec![([(name, "Bob".to_string())].into_iter().collect(), false)];
        app.save_find("Bob only");
        app.show_all();
    }
    h.run_steps(2);
    h.get_by_label(tr("Records")).click();
    h.run_steps(2);
    h.get_by_label(t("Saved Finds")).click();
    h.run_steps(2);
    // Saved Finds › Saved Finds › the find (APP-01): the inner submenu.
    h.get_all_by_label(t("Saved Finds"))
        .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_label("Bob only").click();
    h.run_steps(3);
    assert_eq!(client_names(&mut h), ["Bob"]);

    // Revert Record…: the value before the first change comes back.
    let r = h.state_mut().current_record().unwrap();
    {
        let app = h.state_mut();
        let d = app.doc.as_mut().unwrap();
        let x = d.db.tables.iter_mut().find(|x| x.id == tbl).unwrap();
        x.records[r].values.insert(name, "Robert".into());
        app.editing = Some((tbl, r));
    }
    menu5(&mut h, "Records", t("Revert Record…"));
    h.get_by_label(t("Revert")).click();
    h.run_steps(3);
    assert_eq!(client_names(&mut h), ["Bob"]);
    assert!(h.state().editing.is_none());

    // View menu.
    menu5(&mut h, "View", t("View as Table"));
    assert_eq!(h.state().view, View::Table);
    menu5(&mut h, "View", t("Zoom In"));
    assert_eq!(h.state().win.zoom, 150);
    menu5(&mut h, "View", t("Zoom Out"));
    assert_eq!(h.state().win.zoom, 100);
}

/// A script with steps the app does: Open URL behind a confirmation, Sort
/// Records with dialog (cancelled: error 1), Set Zoom Level, View As.
#[test]
fn script_steps_done_by_the_app() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    clients(&mut h);
    let app = h.state_mut();
    let d = app.doc.as_ref().unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let mut url = Step::new(111);
    url.raw_params.kv.insert(
        (vec![128, 5], 5),
        names.compile("\"https://example.com\"").unwrap().0,
    );
    let mut sort = Step::new(id::SORT);
    if let StepParams::Sort { dialog, .. } = &mut sort.params {
        *dialog = true;
    }
    let mut zoom = Step::new(97);
    zoom.arg = 5;
    let mut view = Step::new(30);
    view.arg = 2;
    let mut err = Step::new(id::SET_VARIABLE);
    err.params = StepParams::SetVariable {
        name: "$$err".into(),
        value: Some(names.compile("Get ( LastError )").unwrap()),
        repetition: None,
    };
    app.engine
        .as_mut()
        .unwrap()
        .scripts
        .push(fmp12::scripts::Script {
            id: 901,
            name: "App steps".into(),
            options: 0,
            steps: vec![url, sort, err, zoom, view],
        });
    app.pending_script = Some(901);
    h.run_steps(3);
    shot(&mut h, "m5_02_open_url");
    h.get_all_by_label("OK").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(
        h.state().steps_ui.opened.as_deref(),
        Some("https://example.com")
    );
    // Sort Records [With dialog]: the dialog, cancelled.
    assert!(h.state().m5.sort.is_some());
    h.run_steps(2);
    shot(&mut h, "m5_02b_sort_from_script");
    h.get_by_label(browse::t("Cancel")).click();
    h.run_steps(4);
    assert_eq!(global(&h, "$$err").as_deref(), Some("1"));
    assert!(h.state().active.is_none());
    assert_eq!(h.state().win.zoom, 150);
    assert_eq!(h.state().view, View::List);
}

/// SCR-16 v1.3 §2.5: Scroll Window in Form view and in List view of a
/// layout taller than the window: End to the bottom, Home to the top,
/// Page Down / Up one window height.
#[test]
fn scroll_window_steps() {
    use fmstore::scripts::{SCROLL_END, SCROLL_HOME, SCROLL_PAGE_DOWN, SCROLL_PAGE_UP};
    let mut app = shop_app();
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    let body = l.parts.iter().find(|p| p.kind == 4).unwrap().top;
    for p in &mut l.parts {
        if p.kind == 4 {
            p.height += 3000.0;
        } else if p.top > body {
            p.top += 3000.0;
        }
    }
    let mut h = harness_for(app);
    h.run_steps(3);
    let mut next = 960;
    let mut run = |h: &mut Harness<'_, App>, steps: Vec<(u16, u16)>| {
        next += 1;
        let steps = steps
            .into_iter()
            .map(|(code, arg)| {
                let mut s = Step::new(code);
                s.arg = arg;
                s
            })
            .collect();
        h.state_mut()
            .engine
            .as_mut()
            .unwrap()
            .scripts
            .push(fmp12::scripts::Script {
                id: next,
                name: format!("Scroll {next}"),
                options: 0,
                steps,
            });
        h.state_mut().pending_script = Some(next);
        h.run_steps(6);
        let a = h.state();
        let id = windows::body_scroll_id(a.wins.file, &a.front_name());
        h.ctx.data(|d| d.get_temp::<[f64; 3]>(id)).unwrap()
    };
    const SCROLL: u16 = 81;
    for view in [1, 2] {
        let [o, page, content] = run(&mut h, vec![(30, view), (SCROLL, SCROLL_END)]);
        assert_eq!(
            h.state().view,
            if view == 1 { View::Form } else { View::List }
        );
        assert!(content > page + 2000.0, "{content} {page}");
        assert!((o - (content - page)).abs() < 1.0, "End: {o}");
        assert_eq!(run(&mut h, vec![(SCROLL, SCROLL_HOME)])[0], 0.0);
        let o = run(
            &mut h,
            vec![(SCROLL, SCROLL_PAGE_DOWN), (SCROLL, SCROLL_PAGE_DOWN)],
        )[0];
        assert!((o - 2.0 * page).abs() < 1.0, "Page Down x2: {o} {page}");
        let o = run(&mut h, vec![(SCROLL, SCROLL_PAGE_UP)])[0];
        assert!((o - page).abs() < 1.0, "Page Up: {o} {page}");
        run(&mut h, vec![(SCROLL, SCROLL_HOME)]);
    }
}

/// Embedded windows (the browser): Move/Resize Window and Adjust Window
/// [Resize to Fit, Maximize, Restore] move and resize the `egui::Window`
/// a New Window is drawn in, and the main window keeps its size.
#[test]
fn embedded_window_geometry() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    assert!(h.ctx.embed_viewports());
    let page = h.ctx.content_rect();
    let app = h.state_mut();
    let d = app.doc.as_ref().unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let calc = |s: &str| names.compile(s).unwrap().0;
    let mut resize = Step::new(119);
    for (p, v) in [(1, "300"), (2, "500"), (3, "40"), (4, "60")] {
        resize.raw_params.kv.insert((vec![128 + p, 5], 5), calc(v));
    }
    let mut small = resize.clone();
    small.raw_params.kv.insert((vec![130, 5], 5), calc("420"));
    let (fit, mut max, mut restore) = (Step::new(31), Step::new(31), Step::new(31));
    (max.arg, restore.arg) = (2, 4);
    let run = |h: &mut Harness<'_, App>, id: u32, steps: Vec<Step>| {
        h.state_mut()
            .engine
            .as_mut()
            .unwrap()
            .scripts
            .push(fmp12::scripts::Script {
                id,
                name: format!("Geometry {id}"),
                options: 0,
                steps,
            });
        h.state_mut().pending_script = Some(id);
        h.run_steps(4);
    };
    let rect = |h: &Harness<'_, App>| {
        let w: Vec<_> = h
            .get_all_by_role(egui::accesskit::Role::Window)
            .map(|n| n.rect())
            .collect();
        assert_eq!(w.len(), 1, "one embedded window");
        w[0]
    };
    // The window, then the content, plus the chrome (menu bar, margins,
    // title bar).
    let near = |r: egui::Rect, w: f32, hgt: f32| {
        assert!((w..w + 60.0).contains(&r.width()), "{r:?}");
        assert!((hgt..hgt + 120.0).contains(&r.height()), "{r:?}");
    };
    run(&mut h, 951, vec![Step::new(id::NEW_WINDOW), resize.clone()]);
    assert_eq!(h.state().window_names().len(), 2);
    let r = rect(&h);
    near(r, 500.0, 300.0);
    assert_eq!(h.state().win.width, 500.0);
    // Moved once shown: top 40, left 60.
    assert_eq!(r.min, page.min + egui::vec2(60.0, 40.0));
    // A second Move/Resize on the shown window.
    run(&mut h, 952, vec![small]);
    near(rect(&h), 420.0, 300.0);
    // Resize to Fit: the layout's size.
    run(&mut h, 953, vec![fit]);
    let (w, hgt) = (h.state().win.width as f32, h.state().win.height as f32);
    assert!(w > 0.0 && (w, hgt) != (420.0, 300.0));
    let fitted = rect(&h);
    near(
        fitted,
        w.min(page.width() - 60.0),
        hgt.min(page.height() - 120.0),
    );
    // Maximize fills the page; Restore gives the size back.
    run(&mut h, 954, vec![max]);
    let r = rect(&h);
    assert!(r.width() >= page.width() - 2.0 && r.height() >= page.height() - 2.0);
    run(&mut h, 955, vec![restore]);
    assert_eq!(rect(&h), fitted);
    // The page itself was never resized.
    assert_eq!(h.ctx.content_rect(), page);
}

/// SCR-16 v1.2 §2.4 (W17), embedded windows: each default style run
/// from a script. `Get ( WindowStyle )` gives 0–3; a Dialog and a Card
/// keep the window they were opened from disabled (a press on it does
/// not bring it forward), a Document and a Floating do not; a Card is
/// centred on its parent's content area (here the page); the OS window
/// each style asks for (a Card's missing title bar) is
/// [`crate::windows::styled`]'s, tested below.
#[test]
fn new_window_styles_run() {
    use fmstore::windows::DEFAULTS;
    for (k, v) in DEFAULTS.iter().enumerate() {
        let mut h = harness_for(shop_app());
        h.run_steps(3);
        let page = h.ctx.content_rect();
        let parent = h.state().front_name();
        let app = h.state_mut();
        let d = app.doc.as_ref().unwrap();
        let names = script::text::Names {
            db: &d.db,
            scripts: &[],
        };
        let mut nw = Step::new(id::NEW_WINDOW);
        let name = names.compile("\"S\"").unwrap().0;
        nw.raw_params.kv.insert((vec![128, 5], 5), name);
        // 200 × 300 at (0, 0): the page's bottom right stays the parent's.
        for (p, x) in [(1, "200"), (2, "300"), (3, "0"), (4, "0")] {
            let c = names.compile(x).unwrap().0;
            nw.raw_params.kv.insert((vec![128 + p, 5], 5), c);
        }
        nw.raw_params.put(&[128], 3, v.to_be_bytes().to_vec());
        let get = names
            .compile("Get ( WindowStyle ) & Get ( StatusAreaState )")
            .unwrap()
            .0;
        let mut set = Step::new(id::SET_VARIABLE);
        set.params = fmp12::scripts::StepParams::SetVariable {
            name: "$$style".into(),
            value: Some(fmp12::scripts::Calc(get)),
            repetition: None,
        };
        app.engine
            .as_mut()
            .unwrap()
            .scripts
            .push(fmp12::scripts::Script {
                id: 960,
                name: "Styles".into(),
                options: 0,
                steps: vec![nw, set],
            });
        app.pending_script = Some(960);
        h.run_steps(4);
        let want = if k == 3 { "33" } else { &format!("{k}1") };
        assert_eq!(global(&h, "$$style").as_deref(), Some(want), "style {k}");
        assert_eq!(h.state().front_name(), "S");
        let blocked = h.state().modal_child(&parent).is_some();
        assert_eq!(blocked, k >= 2, "style {k}");
        let windows: Vec<_> = h
            .get_all_by_role(egui::accesskit::Role::Window)
            .map(|n| n.rect())
            .collect();
        assert_eq!(windows.len(), 1);
        let w = windows[0];
        if k == 3 {
            let c = w.center();
            assert!((c - page.center()).length() < 2.0, "{c:?} {page:?}");
            assert!(w.width() <= page.width() + 1.0);
        }
        // A press on the parent's page: only a Document or a Floating
        // brings it forward.
        let at = page.right_bottom() - egui::vec2(4.0, 4.0);
        h.hover_at(at);
        h.drag_at(at);
        h.run_steps(1);
        h.drop_at(at);
        h.run_steps(3);
        let front = h.state().front_name();
        assert_eq!(front == parent, k < 2, "style {k}: {front}");
    }
}

/// [`crate::windows::styled`]: the OS window each default style asks
/// for (W17's behaviour table).
#[test]
fn new_window_viewports() {
    use egui::WindowLevel;
    use fmstore::windows::DEFAULTS;
    let b = |v: u32| crate::windows::styled(egui::ViewportBuilder::default(), v);
    let doc = b(DEFAULTS[0]);
    assert_eq!(
        (doc.minimize_button, doc.maximize_button, doc.resizable),
        (Some(true), Some(true), Some(true))
    );
    assert_eq!(doc.window_level, None);
    assert_eq!(doc.decorations, None);
    let floating = b(DEFAULTS[1]);
    assert_eq!(floating.window_level, Some(WindowLevel::AlwaysOnTop));
    let dialog = b(DEFAULTS[2]);
    assert_eq!(dialog.minimize_button, Some(false));
    assert_eq!(
        (
            dialog.close_button,
            dialog.maximize_button,
            dialog.resizable
        ),
        (Some(true), Some(true), Some(true))
    );
    let card = b(DEFAULTS[3]);
    assert_eq!(card.decorations, Some(false));
    assert_eq!(card.resizable, Some(false));
    // A window no New Window opened is left alone.
    assert_eq!(b(0).decorations, None);
}

/// Print without dialog goes to the default printer, with dialog to the
/// system viewer (neither reaches the OS in tests); Open Settings, Open
/// Find/Replace and Open Script Workspace open BaseCraft's dialogs, the
/// last one stopping the script; File › Print… prints with dialog.
#[test]
fn print_and_dialog_steps() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    clients(&mut h);
    let app = h.state_mut();
    let d = app.doc.as_ref().unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let mut print = Step::new(43);
    print.options = 0x80;
    let mut after = Step::new(id::SET_VARIABLE);
    after.params = StepParams::SetVariable {
        name: "$$after".into(),
        value: Some(names.compile("1").unwrap()),
        repetition: None,
    };
    app.engine
        .as_mut()
        .unwrap()
        .scripts
        .push(fmp12::scripts::Script {
            id: 902,
            name: "Print steps".into(),
            options: 0,
            steps: vec![print, Step::new(105), Step::new(129), Step::new(88), after],
        });
    app.pending_script = Some(902);
    h.run_steps(6);
    let (path, dialog) = h.state().steps_ui.printed.clone().expect("printed");
    assert!(!dialog);
    assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF"));
    let _ = std::fs::remove_file(&path);
    assert!(h.state().prefs.is_some());
    h.get_by_label(records::t("Find/Replace"));
    assert!(h.state().workspace.open);
    assert!(h.state().active.is_none());
    assert_eq!(global(&h, "$$after"), None);
    h.state_mut().prefs = None;
    h.state_mut().steps_ui.printed = None;
    h.run_steps(2);
    menu5(&mut h, "File", tr("Print…"));
    // PRN-01 v1.9 §2.8: FileMaker's own controls first; OK prints.
    assert!(h.state().steps_ui.printed.is_none());
    assert!(h.state().steps_ui.print_dialog.is_some());
    h.get_by_label("OK").click();
    h.run_steps(2);
    let (path, dialog) = h.state().steps_ui.printed.clone().expect("printed");
    assert!(dialog);
    let _ = std::fs::remove_file(&path);
}

/// PRN-01 v1.9 §2.8, File › Print…: « Imprimer : » the found set (two
/// clients, a page each on the form layout), the current record, or one
/// blank record (the file's records untouched); Annuler prints nothing;
/// the blank-record styles' menu only with blank records. Tests never
/// reach a printer (`print_file`).
#[test]
fn print_dialog_choices() {
    use crate::script_ui::{PrintChoice, PrintRecords};
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    let (t, _) = clients(&mut h);
    let records = |h: &Harness<'_, App>| {
        h.state()
            .doc
            .as_ref()
            .unwrap()
            .db
            .table(t)
            .unwrap()
            .records
            .len()
    };
    let before = records(&h);
    let pages = |h: &mut Harness<'_, App>, c: PrintChoice, blank_menu: bool| -> usize {
        h.state_mut().steps_ui.printed = None;
        h.state_mut().steps_ui.print_dialog = Some(c);
        h.run_steps(2);
        let fr = crate::i18n::french();
        let style = if fr { "telles quelles" } else { "as formatted" };
        let menu = h.query(egui_kittest::kittest::by().value(style));
        assert_eq!(menu.is_some(), blank_menu);
        h.get_by_label("OK").click();
        h.run_steps(2);
        let (path, _) = h.state().steps_ui.printed.clone().expect("printed");
        let b = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let n = |k: &[u8]| b.windows(k.len()).filter(|w| *w == k).count();
        n(b"/Type /Page") - n(b"/Type /Pages")
    };
    let found = pages(&mut h, PrintChoice::default(), false);
    let one = |records| PrintChoice {
        records,
        first_page: "3".into(),
        ..Default::default()
    };
    let current = pages(&mut h, one(PrintRecords::Current), false);
    let blank = pages(&mut h, one(PrintRecords::Blank), true);
    assert_eq!((found, current, blank), (before, 1, 1));
    assert_eq!(records(&h), before);
    // Annuler: nothing printed.
    h.state_mut().steps_ui.printed = None;
    h.state_mut().steps_ui.print_dialog = Some(PrintChoice::default());
    h.run_steps(2);
    h.get_by_label(crate::script_ui::t("Cancel")).click();
    h.run_steps(2);
    assert!(h.state().steps_ui.printed.is_none());
    assert!(h.state().steps_ui.print_dialog.is_none());
}

/// File › Print Setup… (PRN-01 v1.9 §2.8): Paysage and OK set the file's
/// paper, which Print lays its pages out on (an A4 landscape `MediaBox`);
/// Annuler changes nothing. Tests never reach a printer (`print_file`).
#[test]
fn print_setup_dialog() {
    use crate::script_ui::PrintChoice;
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    clients(&mut h);
    let fr = crate::i18n::french();
    let setup = |h: &Harness<'_, App>| h.state().doc.as_ref().unwrap().page_setup;
    assert_eq!(setup(&h), print::PageSetup::default());
    let item = if fr {
        "Configuration de l'impression"
    } else {
        "Print Setup"
    };
    menu5(&mut h, "File", item);
    assert!(h.state().steps_ui.page_setup.is_some());
    h.get_by_label(if fr { "Paysage" } else { "Landscape" })
        .click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert!(h.state().steps_ui.page_setup.is_none());
    assert!(setup(&h).landscape);
    h.state_mut().steps_ui.printed = None;
    h.state_mut().steps_ui.print_dialog = Some(PrintChoice::default());
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(2);
    let (path, _) = h.state().steps_ui.printed.clone().expect("printed");
    let b = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let media = b"/MediaBox [ 0 0 842 595 ]";
    assert!(b.windows(media.len()).any(|w| w == media));
    // Annuler: the setup stays landscape.
    menu5(&mut h, "File", item);
    h.get_by_label("Portrait").click();
    h.run_steps(2);
    h.get_by_label(crate::script_ui::t("Cancel")).click();
    h.run_steps(2);
    assert!(h.state().steps_ui.page_setup.is_none());
    assert!(setup(&h).landscape);
}

/// PRN-02 v1.5 §2.1b: Print's stored page setup (value `87`, cut in
/// 1000-byte pieces) is its job's only; Print Setup's becomes the file's,
/// or fills the dialog, where Annuler leaves the file's alone.
#[test]
fn stored_page_setup_steps() {
    use fmstore::scripts::{PAGE_SETUP, PrintJob, encode_print_blocks};
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    clients(&mut h);
    // `Comm`: a byte, then 1.0, the paper, its printable size.
    let step = |code: u16, options: u32, w: f32, he: f32| {
        let mut c = vec![0];
        for f in [1.0, -12.0, -12.0, w - 12.0, he - 12.0, w - 24.0, he - 24.0] {
            c.extend(f32::to_be_bytes(f));
        }
        let v = encode_print_blocks(&[(PrintJob::TAG, c), (*b"W_PM", vec![0; 3448])]);
        let mut s = Step::new(code);
        s.options = options;
        for (i, piece) in v.chunks(1000).enumerate() {
            let at = (vec![u32::from(PAGE_SETUP)], i as u32 + 1);
            s.raw_params.kv.insert(at, piece.to_vec());
        }
        s
    };
    let run = |h: &mut Harness<'_, App>, s: Step| {
        let scripts = &mut h.state_mut().engine.as_mut().unwrap().scripts;
        scripts.retain(|s| s.id != 902);
        scripts.push(fmp12::scripts::Script {
            id: 902,
            name: "Setup".into(),
            options: 0,
            steps: vec![s],
        });
        h.state_mut().pending_script = Some(902);
        h.run_steps(4);
    };
    let setup = |h: &Harness<'_, App>| h.state().doc.as_ref().unwrap().page_setup;
    // Print, no dialog: Letter landscape for this job, the file's stays A4.
    run(&mut h, step(43, 0x8080, 792.0, 612.0));
    let (path, _) = h.state().steps_ui.printed.clone().expect("printed");
    let b = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let media = b"/MediaBox [ 0 0 792 612 ]";
    assert!(b.windows(media.len()).any(|w| w == media));
    assert_eq!(setup(&h), print::PageSetup::default());
    // Print Setup, no dialog: A5 for the file. An unknown paper: no change.
    let a5 = print::PageSetup {
        size: 4,
        landscape: false,
    };
    run(&mut h, step(42, 0x80, 420.0, 595.0));
    assert_eq!(setup(&h), a5);
    run(&mut h, step(42, 0x80, 300.0, 300.0));
    assert_eq!(setup(&h), a5);
    // With dialog: it opens on the stored setup.
    let a3 = print::PageSetup {
        size: 3,
        landscape: true,
    };
    for (button, after) in [(crate::script_ui::t("Cancel"), a5), ("OK", a3)] {
        run(&mut h, step(42, 0, 1191.0, 842.0));
        assert_eq!(h.state().steps_ui.page_setup, Some(a3));
        h.get_by_label(button).click();
        h.run_steps(3);
        assert_eq!(setup(&h), after);
        assert!(h.state().active.is_none());
    }
}

/// Tools › Script Debugger: the script stops at its first step; Step,
/// the Data Viewer's Current tab, Run; a breakpoint, Run to it, Halt.
#[test]
fn script_debugger_flow() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    add_script(
        &mut h,
        902,
        "Debug me",
        &[
            (id::SET_VARIABLE, "$a", "1"),
            (id::SET_VARIABLE, "$b", "$a + 1"),
            (id::SET_VARIABLE, "$$done", "$b"),
        ],
    );
    h.get_by_label(tr("Tools")).click();
    h.run_steps(2);
    h.get_by_label(tr("Script Debugger")).click();
    h.run_steps(3);
    assert!(h.state().debugger.open);
    h.state_mut().pending_script = Some(902);
    h.run_steps(3);
    let at = |h: &Harness<'_, App>| {
        h.state()
            .active
            .as_ref()
            .filter(|a| a.wait == script::Suspend::Breakpoint)
            .and_then(|a| a.run.current())
    };
    assert_eq!(at(&h), Some((902, 0)));
    shot(&mut h, "m5_03_debugger");
    h.get_by_label(debugger::t("Step")).click();
    h.run_steps(3);
    assert_eq!(at(&h), Some((902, 1)));
    // Data Viewer › Current: the local variable $a.
    {
        let app = h.state_mut();
        app.data_viewer = true;
        app.debugger.current_tab = true;
    }
    h.run_steps(3);
    h.get_by_label("$a");
    shot(&mut h, "m5_04_data_viewer_current");
    // Both tool windows open at the same place in the tests: the Data
    // Viewer, on top, is closed first.
    h.state_mut().data_viewer = false;
    h.run_steps(2);
    h.get_by_label(debugger::t("Run")).click();
    h.run_steps(3);
    assert!(h.state().active.is_none());
    assert_eq!(global(&h, "$$done").as_deref(), Some("2"));

    // A breakpoint on the last step, Run to it, then Halt.
    h.state_mut().workspace.breakpoints.insert((902, 2));
    h.state_mut()
        .engine
        .as_mut()
        .unwrap()
        .session
        .globals
        .clear();
    h.state_mut().pending_script = Some(902);
    h.run_steps(3);
    h.get_by_label(debugger::t("Run")).click();
    h.run_steps(3);
    assert_eq!(at(&h), Some((902, 2)));
    h.get_by_label(debugger::t("Halt Script")).click();
    h.run_steps(3);
    assert!(h.state().active.is_none());
    assert_eq!(global(&h, "$$done"), None);
}

/// SCR-02 v1.1.1 §2.6, script `DB1`: `$a = 1`; Go to Record [999999];
/// `$b = 2`; `$c = 3`. Idle buttons; the stop before step 1; Pause on
/// Error; Continue to the end; Set Next Step; Stop. *Authentifier le
/// script* greyed in every state (full-access account, v1.1.1).
#[test]
fn script_debugger_scr02() {
    use fmp12::scripts::RecordDest;
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    add_script(
        &mut h,
        904,
        "DB1",
        &[
            (id::SET_VARIABLE, "$$a", "1"),
            (id::GO_TO_RECORD, "", ""),
            (id::SET_VARIABLE, "$$b", "2"),
            (id::SET_VARIABLE, "$$c", "3"),
        ],
    );
    {
        let app = h.state_mut();
        let calc = {
            let d = app.doc.as_ref().unwrap();
            let names = script::text::Names {
                db: &d.db,
                scripts: &[],
            };
            names.compile("999999").unwrap()
        };
        let s = app.engine.as_mut().unwrap().scripts.last_mut().unwrap();
        s.steps[1].params = StepParams::GoToRecord {
            dest: RecordDest::ByCalc(calc),
            exit_after_last: false,
            dialog: false,
        };
        app.debugger.open = true;
    }
    h.run_steps(3);
    let enabled = |h: &Harness<'_, App>, k: &'static str| {
        !h.get_by_label(debugger::t(k))
            .accesskit_node()
            .is_disabled()
    };
    let all = [
        "Edit Script",
        "Run",
        "Halt Script",
        "Step",
        "Step Into",
        "Step Out",
        "Set Next Step",
    ];
    let lock = |h: &Harness<'_, App>| enabled(h, "Authenticate Script");
    assert!(!lock(&h), "the lock enabled while idle");
    // Idle: only the triggers toggle and the Data Viewer; no error.
    for k in all {
        assert!(!enabled(&h, k), "{k} enabled while idle");
    }
    assert!(enabled(&h, "Enable Script Triggers"));
    assert!(enabled(&h, "Open Data Viewer"));
    h.get_by_label(&debugger::error_text(0));
    let at = |h: &Harness<'_, App>| {
        h.state()
            .active
            .as_ref()
            .filter(|a| a.wait == script::Suspend::Breakpoint)
            .and_then(|a| a.run.current())
    };
    let clear = |h: &mut Harness<'_, App>| {
        let e = h.state_mut().engine.as_mut().unwrap();
        e.session.globals.clear();
    };
    let run = |h: &mut Harness<'_, App>| {
        h.state_mut().pending_script = Some(904);
        h.run_steps(3);
    };
    let click = |h: &mut Harness<'_, App>, k: &'static str| {
        h.get_by_label(debugger::t(k)).click();
        h.run_steps(3);
    };
    // Stops before step 1, every button enabled; the current step marked.
    run(&mut h);
    assert_eq!(at(&h), Some((904, 0)));
    for k in all {
        assert!(enabled(&h, k), "{k} disabled while paused");
    }
    assert!(!lock(&h), "the lock enabled before step 1");
    h.get_by_label(debugger::t("Current Step"));
    // Pause on Error, Continue: stops on step 3, after the failing step.
    h.get_by_label(debugger::t("Pause on error")).click();
    h.run_steps(2);
    assert!(h.state().debugger.pause_on_error);
    click(&mut h, "Run");
    assert_eq!(at(&h), Some((904, 2)));
    h.get_by_label(&debugger::error_text(101));
    assert_eq!(global(&h, "$$b"), None);
    // Continue again: the end; idle, « [0] ».
    click(&mut h, "Run");
    assert!(h.state().active.is_none());
    assert_eq!(global(&h, "$$c").as_deref(), Some("3"));
    h.get_by_label(&debugger::error_text(0));
    // Set Next Step: step 4 selected, steps 2 and 3 skipped.
    clear(&mut h);
    run(&mut h);
    click(&mut h, "Step");
    assert_eq!(at(&h), Some((904, 1)));
    let line = {
        let app = h.state();
        let (d, e) = (app.doc.as_ref().unwrap(), app.engine.as_ref().unwrap());
        let s = e.scripts.iter().find(|s| s.id == 904).unwrap();
        let names = script::text::Names {
            db: &d.db,
            scripts: &e.scripts,
        };
        script::text::step_text_in(&s.steps[3], &names, i18n::french())
    };
    h.get_by_label(&line).click();
    h.run_steps(2);
    assert_eq!(h.state().debugger.selected, Some(3));
    click(&mut h, "Set Next Step");
    assert_eq!(at(&h), Some((904, 3)));
    assert_eq!(global(&h, "$$a").as_deref(), Some("1"));
    click(&mut h, "Step");
    assert!(h.state().active.is_none());
    assert_eq!(global(&h, "$$b"), None);
    assert_eq!(global(&h, "$$c").as_deref(), Some("3"));
    // Stop halts the script.
    clear(&mut h);
    run(&mut h);
    click(&mut h, "Step");
    assert!(!lock(&h), "the lock enabled after a step");
    click(&mut h, "Halt Script");
    assert!(h.state().active.is_none());
    assert!(!lock(&h), "the lock enabled after Stop");
    assert_eq!(global(&h, "$$a").as_deref(), Some("1"));
    assert_eq!(global(&h, "$$c"), None);
}

/// Install OnTimer Script: the app runs the script every interval.
#[test]
fn on_timer_script_runs() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    add_script(
        &mut h,
        903,
        "Tick",
        &[(id::SET_VARIABLE, "$$tick", "$$tick + 1")],
    );
    h.state_mut().engine.as_mut().unwrap().timer = Some(script::Timer {
        script: 903,
        parameter: None,
        interval: 0.2,
    });
    for _ in 0..30 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let n: u32 = global(&h, "$$tick").unwrap().parse().unwrap();
    assert!(n >= 2, "{n}");
}

/// blank.fmp12 protected: Admin "test123" and "viewer" "test123" in a
/// read-only set (that cannot see the file's layouts with `hide_layouts`).
fn protected_blank(hide_layouts: bool) -> Vec<u8> {
    use fmp12::security::{self, Security};
    let f =
        fmp12::File::from_bytes(include_bytes!("../../fmp12/assets/blank.fmp12").to_vec()).unwrap();
    let s = Security::load(&f).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut set = new.sets[2].clone();
    set.name = "Viewers".into();
    set.set_flag(security::flag::EXPORT, false);
    if hide_layouts {
        for l in fmp12::layouts::layouts(&f).unwrap() {
            set.set_item(security::LAYOUTS, Some(l.id), security::NO_ACCESS, 0);
        }
    }
    let id = new.add_set(set);
    new.add_account(security::Account::new("viewer", "test123", id));
    for a in new.accounts.iter_mut().filter(|a| a.name == "Admin") {
        a.set_password("test123");
    }
    security::save(&f, &admin, &new).unwrap()
}

/// A protected file asks for an account; a wrong password gets
/// FileMaker's alert, the right one opens the file with that account's
/// privileges: new records are refused with the privilege alert, and
/// File › Manage › Security… is off.
#[test]
fn login_dialog_and_privileges() {
    let mut app = App::default();
    app.open("Sec".into(), protected_blank(false));
    assert!(app.doc.is_none() && app.security.login.is_some());
    // Pre-filled with the user name; the guest is inactive: no guest button.
    let l = app.security.login.as_mut().unwrap();
    assert_eq!(l.account, security_ui::os_user_name());
    assert!(!l.guest);
    l.account.clear();
    let mut h = harness_for(app);
    h.run_steps(2);
    shot(&mut h, "s01_login");
    assert!(
        h.query_by_label(security_ui::t("Sign In as Guest"))
            .is_none()
    );
    h.get_by_label(security_ui::t("Account Name:")).focus();
    h.get_by_label(security_ui::t("Account Name:"))
        .type_text("viewer");
    h.get_by_label(security_ui::t("Password:")).focus();
    h.get_by_label(security_ui::t("Password:"))
        .type_text("wrong");
    h.run_steps(1);
    h.get_by_label(security_ui::t("Log In")).click();
    h.run_steps(2);
    assert!(h.state().doc.is_none());
    h.get_by_label(security_ui::wrong_password());
    shot(&mut h, "s02_wrong_password");
    h.get_by_label(security_ui::t("Password:")).focus();
    h.get_by_label(security_ui::t("Password:"))
        .type_text("test123");
    h.run_steps(1);
    h.get_by_label(security_ui::t("Log In")).click();
    h.run_steps(3);
    let d = h.state().doc.as_ref().expect("opened");
    assert_eq!(d.db.session().unwrap().account_name(), "viewer");
    assert!(!d.db.full_access());

    h.state_mut().new_record();
    h.run_steps(3);
    h.get_by_label(security_ui::denied());
    shot(&mut h, "s03_denied");
    h.get_by_label("OK").click();
    h.run_steps(2);

    // No export privilege: File › Export Records… is refused.
    h.get_by_label(tr("File")).click();
    h.run_steps(2);
    h.get_by_label(records::t("Export Records…")).click();
    h.run_steps(3);
    h.get_by_label(security_ui::denied());
    h.get_by_label("OK").click();
    h.run_steps(2);

    h.get_by_label(tr("File")).click();
    h.run_steps(2);
    h.get_by_label(security_ui::t("Manage")).click();
    h.run_steps(2);
    assert!(
        h.get_by_label(security_ui::t("Security…"))
            .accesskit_node()
            .is_disabled()
    );
}

/// Import Records › « New Table » needs what Manage Database needs, full
/// access: refused with the privilege alert, the target stays.
#[test]
fn import_new_table_needs_full_access() {
    let mut app = App::default();
    app.open("Sec".into(), protected_blank(false));
    let l = app.security.login.take().unwrap();
    let db = Database::load_as(&l.file, "viewer", "test123").unwrap();
    app.opened(l.name, db, l.file);
    app.start_import("clients.csv".into(), b"a,b\r\n".to_vec());
    let mut h = harness_for(app);
    h.run_steps(3);
    let target = |h: &Harness<'_, App>| {
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .filter_map(|n| n.accesskit_node().value())
            .find(|v| v.starts_with(records::t("Current Table")))
    };
    let cur = target(&h).expect("the target menu");
    h.query_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(&cur))
        .unwrap()
        .click();
    h.run_steps(3);
    h.get_by_label(&format!("{} (“clients”)", records::t("New Table")))
        .click();
    h.run_steps(3);
    h.get_by_label(security_ui::denied());
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(h.query_by_label(security_ui::denied()).is_none());
    assert_eq!(target(&h), Some(cur));
}

/// Layouts the account has no access to are not listed; full access sees
/// them, and Manage Security lists the accounts and sets.
#[test]
fn hidden_layouts_and_manage_security() {
    let bytes = protected_blank(true);
    let open_as = |account: &str| {
        let mut app = App::default();
        app.open("Sec".into(), bytes.clone());
        let l = app.security.login.take().unwrap();
        let db = Database::load_as(&l.file, account, "test123").unwrap();
        app.opened(l.name, db, l.file);
        app
    };
    assert!(open_as("viewer").doc.unwrap().layouts.is_empty());
    let admin = open_as("admin");
    assert!(!admin.doc.as_ref().unwrap().layouts.is_empty());
    let mut h = harness_for(admin);
    h.run_steps(2);
    h.get_by_label(tr("File")).click();
    h.run_steps(2);
    h.get_by_label(security_ui::t("Manage")).click();
    h.run_steps(2);
    h.get_by_label(security_ui::t("Security…")).click();
    h.run_steps(3);
    shot(&mut h, "s04_manage_security");
    h.get_by_label("viewer");
    // The sets are under Advanced Settings (VIS-36's list has none).
    h.get_all_by_label(security_ui::t("Advanced Settings..."))
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    assert!(h.query_all_by_label("Viewers").count() >= 2);
}

/// `viewer` (password `test123`) runs Change Password [With dialog] with
/// the step's `params` (old, new), then `$$err = Get ( LastError )`; the
/// harness stops on the dialog.
fn change_password_step(params: &[(u32, &str)]) -> Harness<'static, App> {
    let mut app = App::default();
    app.open("Sec".into(), protected_blank(false));
    let l = app.security.login.take().unwrap();
    let db = Database::load_as(&l.file, "viewer", "test123").unwrap();
    app.opened(l.name, db, l.file);
    app.trigger_queue.clear();
    let d = app.doc.as_ref().unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let mut cp = Step::new(83);
    for (p, v) in params {
        cp.raw_params
            .kv
            .insert((vec![*p, 5], 5), names.compile(v).unwrap().0);
    }
    let mut err = Step::new(id::SET_VARIABLE);
    err.params = StepParams::SetVariable {
        name: "$$err".into(),
        value: Some(names.compile("Get ( LastError )").unwrap()),
        repetition: None,
    };
    app.engine
        .as_mut()
        .unwrap()
        .scripts
        .push(fmp12::scripts::Script {
            id: 902,
            name: "cp".into(),
            options: 0,
            steps: vec![cp, err],
        });
    app.pending_script = Some(902);
    let mut h = harness_for(app);
    h.run_steps(3);
    h
}

/// SEC-01 v1.6 L30, the step's dialog without step passwords: a
/// confirmation that differs gives the mismatch alert and keeps the
/// dialog with its contents (then *Annuler*: 1); a wrong old password
/// closes it with no alert (212), new = old too (209); the password is
/// unchanged and the session keeps its account.
#[test]
fn change_password_step_dialog_errors() {
    use fmstore::accounts::MISMATCH;
    let mut h = change_password_step(&[]);
    let typed = ["test123", "Nx7!kq2#Lm", "Nx7!kq2#Lz"].map(String::from);
    h.state_mut().active.as_mut().unwrap().inputs = typed.to_vec();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert_eq!(h.state().messages, [(String::new(), MISMATCH.to_string())]);
    h.get_by_label(MISMATCH);
    assert_eq!(h.state().active.as_ref().unwrap().inputs, typed);
    h.state_mut().messages.clear();
    h.run_steps(2);
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert!(h.state().active.is_none());
    assert_eq!(global(&h, "$$err").as_deref(), Some("1"));

    for (old, new, code) in [
        ("wrongold9", "newpw1", "212"),
        ("test123", "test123", "209"),
    ] {
        let mut h = change_password_step(&[]);
        h.state_mut().active.as_mut().unwrap().inputs = [old, new, new].map(String::from).to_vec();
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(h.state().active.is_none());
        assert!(h.state().messages.is_empty(), "{code}");
        assert_eq!(global(&h, "$$err").as_deref(), Some(code));
        let db = &mut h.state_mut().doc.as_mut().unwrap().db;
        assert_eq!(db.session().unwrap().account_name(), "viewer");
        assert_eq!(db.relogin("viewer", "test123"), Ok(()));
        assert_eq!(db.relogin("viewer", "newpw1"), Err(212));
    }
}

/// SEC-01 v1.5 L29: Change Password [With dialog] with the step's old
/// and new passwords opens pre-filled (old; new twice, masked; *Qualité*
/// of the new one); what the fields hold at OK counts: retyped new
/// passwords become the password, OK unchanged makes the step's new one
/// the password. The step returns 0 both times.
#[test]
fn change_password_step_dialog_prefilled() {
    use fmstore::accounts::{CHANGE_LABELS, CHANGE_STEP_TEXT};
    for typed in [Some("typed2"), None] {
        // Change Password [With dialog], old and new from the step.
        let mut h = change_password_step(&[(128, "\"test123\""), (129, "\"stepNew1\"")]);
        shot(&mut h, "s05_change_password_step");
        assert_eq!(
            h.state().active.as_ref().unwrap().inputs,
            ["test123", "stepNew1", "stepNew1"]
        );
        h.get_by_label(CHANGE_STEP_TEXT);
        h.get_by_label(CHANGE_LABELS[0]);
        h.get_by_label("viewer");
        for label in &CHANGE_LABELS[1..] {
            h.get_by_label(label);
        }
        h.get_by_label("Faible");
        h.get_by_label("Annuler");
        if let Some(t) = typed {
            let inputs = &mut h.state_mut().active.as_mut().unwrap().inputs;
            inputs[1] = t.into();
            inputs[2] = t.into();
            h.run_steps(2);
        }
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(h.state().active.is_none());
        assert_eq!(global(&h, "$$err").as_deref(), Some("0"));
        let now = typed.unwrap_or("stepNew1");
        let db = &mut h.state_mut().doc.as_mut().unwrap().db;
        for pw in ["test123", "stepNew1", "typed2"] {
            let want = if pw == now { Ok(()) } else { Err(212) };
            assert_eq!(db.relogin("viewer", pw), want, "{now}");
        }
    }
}

#[track_caller]
fn sign_in(h: &mut Harness<'static, App>, password: &str) {
    h.get_by_label(security_ui::t("Password:")).focus();
    h.run_steps(1);
    h.get_by_label(security_ui::t("Password:"))
        .type_text(password);
    h.run_steps(1);
    h.get_by_label(security_ui::t("Log In")).click();
    h.run_steps(3);
}

/// SEC-01 §2.3–2.4: the 4th failed login abandons the opening; an account
/// that must change its password gets « Modifier mot de passe », where a
/// wrong old password goes back to the login dialog, a confirmation that
/// differs keeps the dialog, and a valid change opens the file.
/// The blank file with Admin / `test123` and `carol` / `test123`, who
/// must change her password, in its login dialog as `carol`.
fn carol_login() -> Harness<'static, App> {
    use fmp12::security::{self, Security};
    let f =
        fmp12::File::from_bytes(include_bytes!("../../fmp12/assets/blank.fmp12").to_vec()).unwrap();
    let s = Security::load(&f).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut carol = security::Account::new("carol", "test123", 2);
    carol.must_change = true;
    new.add_account(carol);
    for a in new.accounts.iter_mut().filter(|a| a.name == "Admin") {
        a.set_password("test123");
    }
    let bytes = security::save(&f, &admin, &new).unwrap();
    let mut app = App::default();
    app.open("Sec".into(), bytes);
    app.security.login.as_mut().unwrap().account = "carol".into();
    let mut h = harness_for(app);
    h.run_steps(2);
    h
}

#[test]
fn login_attempts_and_forced_change() {
    let open = carol_login;

    let mut h = open();
    for _ in 0..3 {
        sign_in(&mut h, "wrong");
        assert!(h.state().security.login.is_some());
    }
    sign_in(&mut h, "wrong");
    assert!(h.state().security.login.is_none() && h.state().doc.is_none());

    let mut h = open();
    sign_in(&mut h, "test123");
    assert!(h.state().security.login.as_ref().unwrap().change.is_some());
    h.run_steps(1);
    h.get_by_label(security_ui::t("Change Password"));
    h.get_by_label(security_ui::t("Old password:")).focus();
    h.get_by_label(security_ui::t("Old password:"))
        .type_text("nope");
    h.run_steps(1);
    h.get_by_label("OK").click();
    h.run_steps(2);
    h.get_by_label(security_ui::wrong_password());
    // v1.2 (L14): a failed attempt.
    assert_eq!(h.state().security.login.as_ref().unwrap().attempts, 1);
    // The login modal takes input again a few frames after the change
    // dialog closes; the fields are set directly from here on.
    h.state_mut().security.login.as_mut().unwrap().password = "test123".into();
    h.run_steps(5);
    h.get_by_label(security_ui::t("Log In")).click();
    h.run_steps(3);
    let set = |h: &mut Harness<'static, App>, confirm: &str| {
        let l = h.state_mut().security.login.as_mut().unwrap();
        *l.change.as_mut().unwrap() = security_ui::Change {
            old: "test123".into(),
            new: "test456".into(),
            confirm: confirm.into(),
            error: None,
        };
        h.run_steps(5);
        h.get_by_label("OK").click();
        h.run_steps(2);
    };
    set(&mut h, "test789");
    let c = h.state().security.login.as_ref().unwrap().change.as_ref();
    assert_eq!(
        c.unwrap().error.as_deref(),
        Some(security_ui::t(
            "The passwords in the “New password” and “Confirm password” fields do not match. Try again."
        ))
    );
    set(&mut h, "test456");
    let d = h.state().doc.as_ref().expect("opened");
    assert_eq!(d.db.session().unwrap().account_name(), "carol");
}

/// SEC-01 v1.2 L14, L15: *Annuler* in the change dialog goes back to the
/// login dialog without counting; a wrong old password counts, and the
/// 4th failure ends the opening although each login was right.
#[test]
fn change_dialog_cancel_and_wrong_old_password() {
    let mut h = carol_login();
    let sign_in = |h: &mut Harness<'static, App>| {
        h.state_mut().security.login.as_mut().unwrap().password = "test123".into();
        h.run_steps(5);
        h.get_by_label(security_ui::t("Log In")).click();
        h.run_steps(3);
        assert!(h.state().security.login.as_ref().unwrap().change.is_some());
        h.run_steps(5);
    };
    for _ in 0..2 {
        sign_in(&mut h);
        h.get_by_label(security_ui::t("Cancel")).click();
        h.run_steps(2);
        let l = h.state().security.login.as_ref().unwrap();
        assert!(l.change.is_none() && l.attempts == 0);
    }
    for n in 1..=4 {
        sign_in(&mut h);
        let l = h.state_mut().security.login.as_mut().unwrap();
        l.change.as_mut().unwrap().old = "nope".into();
        h.run_steps(5);
        h.get_by_label("OK").click();
        h.run_steps(2);
        if n < 4 {
            assert_eq!(h.state().security.login.as_ref().unwrap().attempts, n);
        }
    }
    assert!(h.state().security.login.is_none() && h.state().doc.is_none());
}

/// The fixture `blank.fmp12` on disk.
fn blank_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fmp12/assets/blank.fmp12")
}

fn launch_harness(recent: Vec<String>, favorites: Vec<String>) -> Harness<'static, App> {
    prefs::set(prefs::Prefs {
        french: Some(true),
        recent,
        favorites,
        ..Default::default()
    });
    let mut h = harness_dt(App::default(), 1.0 / 30.0);
    h.run_steps(2);
    h
}

/// With no file open the Launch Center shows: Favorites, Recent, Create;
/// Create › Blank makes a new file.
#[test]
fn launch_center_create_blank() {
    let mut h = launch_harness(Vec::new(), Vec::new());
    for tab in ["Favorites", "Recent", "Create"] {
        assert!(
            h.query_all_by_label(launch::t(tab)).next().is_some(),
            "{tab}"
        );
    }
    // No recent files: Create first.
    assert!(h.query_all_by_label(launch::t("Blank")).next().is_some());
    shot(&mut h, "launch_create");
    // The tile or tab first, its caption after it.
    h.get_all_by_label(launch::t("Convert"))
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    assert!(h.state().launch.convert);
    shot(&mut h, "launch_convert");
    // The tile or tab first, its caption after it.
    h.get_all_by_label(launch::t("Favorites"))
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    assert!(h.query_by_label(launch::t("Add App")).is_some());
    shot(&mut h, "launch_favorites");
    // The tile or tab first, its caption after it.
    h.get_all_by_label(launch::t("Create"))
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_all_by_label(launch::t("Blank"))
        .find(|n| n.rect().left() < 400.0)
        .unwrap()
        .click();
    h.run_steps(2);
    // The blue Create button (the tab has the same label).
    let create = |h: &mut Harness<'_, App>| {
        h.get_all_by_label(launch::t("Create"))
            .find(|n| n.rect().left() > 400.0)
            .unwrap()
            .click();
        h.run_steps(3);
    };
    // APP-14 B02: « Enregistrer sous » cancelled: no file, the Launch
    // Center still on Create.
    create(&mut h);
    assert!(h.state().doc.is_none());
    assert!(h.query_all_by_label(launch::t("Blank")).next().is_some());
    // B03: named at once, written, Manage Database on its table.
    let dir = std::env::temp_dir().join(format!("bc_launch_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("Z3.fmp12");
    launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(p.clone()));
    create(&mut h);
    assert!(p.exists());
    let d = h.state().doc.as_ref().expect("a new file");
    assert_eq!(d.name, "Z3");
    assert_eq!(d.db.tables.len(), 1);
    assert_eq!(d.db.tables[0].name, "Z3");
    // FileMaker's standard fields (VIS-40's description says so).
    assert_eq!(d.db.tables[0].fields.len(), 5);
    assert!(h.state().manage_db.is_some());
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

/// Recent lists the recent files; a double click on one opens it.
#[test]
fn launch_center_recent_opens_on_double_click() {
    let p = blank_path().to_string_lossy().into_owned();
    let mut h = launch_harness(
        vec![p.clone(), r"C:\Somewhere\Else\Missing.fmp12".into()],
        vec![p],
    );
    assert!(h.query_by_label("Missing").is_some());
    shot(&mut h, "launch_recent");
    h.get_by_label("blank").click();
    h.run_steps(2);
    assert_eq!(h.state().launch.selected, Some(0));
    assert!(h.state().doc.is_none(), "a single click only selects");
    h.run_steps(10);
    h.get_by_label("blank").click();
    h.get_by_label("blank").click();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert_eq!(
        h.state().doc.as_ref().map(|d| d.name.as_str()),
        Some("blank")
    );
}

/// Create › Convert's conversion: a field per column, a record per row.
#[test]
fn convert_csv_makes_a_file() {
    let mut app = App::default();
    app.open_more(
        "People.csv".into(),
        b"Name,City\nAda,London\nAlan,Wilmslow\n".to_vec(),
    );
    let d = app.doc.as_ref().unwrap();
    assert_eq!(d.name, "People");
    let t = &d.db.tables[0];
    let names: Vec<&str> = t.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Name", "City"]);
    assert_eq!(t.records.len(), 2);
    assert_eq!(app.view, View::Table);
}

/// A file with a checkbox set, a radio button set, a drop-down calendar
/// and a concealed edit box on one layout, one record.
fn controls_app() -> App {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    use fmp12::valuelists::Source;
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Things").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    let mut fields = Vec::new();
    for (n, dt) in [
        ("Colors", DataType::Text),
        ("Size", DataType::Text),
        ("Due", DataType::Date),
        ("Secret", DataType::Text),
    ] {
        fields.push(db.add_field(&mut file, t, &FieldSpec::new(n, dt)).unwrap());
    }
    let colors = Source::Custom("Red\rGreen\rBlue".into());
    let colors = db.add_value_list(&mut file, "Colors", &colors).unwrap();
    let sizes = Source::Custom("S\rM\rL".into());
    let sizes = db.add_value_list(&mut file, "Sizes", &sizes).unwrap();
    let r = db.new_record(t).unwrap();
    let march = calc::Value::Date(calc::value::day_number(2026, 3, 1));
    db.set_values(
        t,
        r,
        &[
            (fields[0], "Blue".into()),
            (fields[2], engine::stored_text(&march, &db.locale)),
            (fields[3], "hunter2".into()),
        ],
    );
    let file = fmp12::File::from_bytes(db.save(&file).unwrap()).unwrap();
    let mut layouts = fmp12::layouts::layouts(&file).unwrap();
    let lay = layouts.iter_mut().find(|l| l.name == "Things").unwrap();
    let to = lay.table_occurrence & 0xFFF;
    let top = lay.parts.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    let arrow = fmp12::layouts::field_flags::ARROW;
    let specs = [
        (3, Some(colors), 40.0, 0),
        (4, Some(sizes), 22.0, 0),
        (6, None, 22.0, arrow),
        (0, None, 22.0, fmp12::layouts::field_flags::CONCEALED),
    ];
    for (n, (f, (display, vl, h, flags))) in fields.into_iter().zip(specs).enumerate() {
        let left = 10.0 + 200.0 * n as f64;
        lay.objects.push(fmp12::layouts::LayoutObject {
            id: 100 + n as u64,
            kind: 1,
            bounds: fmp12::layouts::Bounds {
                top,
                left,
                bottom: top + h,
                right: left + 180.0,
            },
            field: Some((0x104000 | to, f as u64, 1)),
            display,
            value_list: vl,
            field_flags: flags,
            ..Default::default()
        });
    }
    let bytes = fmp12::save::save_layouts(&file, &layouts).unwrap();
    let mut app = App::default();
    app.open("Things".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Things").unwrap();
    app
}

fn thing(h: &Harness<'_, App>, field: &str) -> String {
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = &db.tables[0];
    db.value(t.id, 0, t.field_by_name(field).unwrap().id)
        .to_text()
}

/// Checkbox and radio button sets toggle and pick their value list's
/// values; the drop-down calendar writes the picked day; a concealed edit
/// box shows bullets.
#[test]
fn control_styles_in_browse_and_find() {
    let mut h = harness_for(controls_app());
    h.run_steps(3);
    shot(&mut h, "controls_browse");
    assert!(h.query_by_label("hunter2").is_none());
    h.get_by_label("Red").click();
    h.run_steps(2);
    assert_eq!(thing(&h, "Colors"), "Red\rBlue");
    h.get_by_label("Blue").click();
    h.run_steps(2);
    assert_eq!(thing(&h, "Colors"), "Red");
    h.get_by_label("M").click();
    h.run_steps(2);
    assert_eq!(thing(&h, "Size"), "M");
    h.get_by_label("L").click();
    h.run_steps(2);
    assert_eq!(thing(&h, "Size"), "L");
    // APP-04: a pick is not typed into a field, so Undo has nothing to
    // take back.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(thing(&h, "Size"), "L");
    // The calendar opens on the field's month: March 2026.
    click_input(&mut h, 0);
    h.get_by_label("March 2026");
    shot(&mut h, "controls_calendar");
    h.get_by_label("15").click();
    h.run_steps(3);
    let due = calc::value::parse_date(&thing(&h, "Due"));
    assert_eq!(due, Some(calc::value::day_number(2026, 3, 15)));
    assert!(h.query_by_label("March 2026").is_none());
    // Find mode: the sets stay sets and fill the request.
    h.state_mut().mode = Some(Mode::Find);
    h.run_steps(2);
    h.get_by_label("Green").click();
    h.run_steps(2);
    let colors = {
        let t = &h.state().doc.as_ref().unwrap().db.tables[0];
        t.field_by_name("Colors").unwrap().id
    };
    assert_eq!(
        h.state().request.get(&colors).map(String::as_str),
        Some("Green")
    );
}

/// LAY-03 v1.13 V73 (`n11`): under the system's settings (French) the
/// drop-down calendar is in French, its weeks from Monday; picking 17
/// December 2026 stores the file's form `12/17/2026`, shown `17/12/2026`.
#[test]
fn calendar_under_system_settings() {
    let mut app = controls_app();
    let d = app.doc.as_mut().unwrap();
    d.db.locale = fmp12::schema::Locale::default();
    let t = d.db.tables[0].id;
    let due = d.db.tables[0].field_by_name("Due").unwrap().id;
    d.db.set_values(t, 0, &[(due, "12/6/2026".into())]);
    let mut h = harness_for(app);
    calc::functions::set_use_system_formats(true);
    h.run_steps(3);
    crate::i18n::set_french(Some(true));
    h.run_steps(2);
    click_input(&mut h, 0);
    h.get_by_label("décembre 2026");
    h.get_by_label("lun.");
    h.get_by_label("dim.");
    h.get_by_label("17").click();
    h.run_steps(3);
    let db = &h.state().doc.as_ref().unwrap().db;
    let raw = db.stored_rep(t, 0, due, 1).unwrap_or_default().to_string();
    assert_eq!(raw, "12/17/2026");
    let shown = crate::system_form(&raw, fmp12::schema::DataType::Date, &db.locale);
    assert_eq!(shown, "17/12/2026");
    crate::i18n::set_french(None);
}

/// LAY-03 v1.14 V77 (`n12`): under the file's settings the calendar is
/// still the system's (French names, Monday first, « Aujourd'hui : » with
/// today in the system's form); only the stored value is the file's.
#[test]
fn calendar_under_file_settings() {
    let mut app = controls_app();
    let d = app.doc.as_mut().unwrap();
    d.db.locale = fmp12::schema::Locale::default();
    let t = d.db.tables[0].id;
    let due = d.db.tables[0].field_by_name("Due").unwrap().id;
    d.db.set_values(t, 0, &[(due, "12/6/2026".into())]);
    let mut h = harness_for(app);
    calc::functions::set_use_system_formats(false);
    crate::i18n::set_french(Some(true));
    h.run_steps(3);
    click_input(&mut h, 0);
    h.get_by_label("décembre 2026");
    let heads: Vec<f32> = ["lun.", "dim."]
        .map(|s| h.get_by_label(s).rect().left())
        .into();
    assert!(heads[0] < heads[1], "Monday first");
    let today = calc::functions::builtin_get("CurrentDate")
        .and_then(|v| v.to_date())
        .unwrap();
    let (y, m, d) = calc::value::civil(today);
    h.get_by_label(&format!("Aujourd'hui : {d:02}/{m:02}/{y}"));
    h.get_by_label("17").click();
    h.run_steps(3);
    let db = &h.state().doc.as_ref().unwrap().db;
    let raw = db.stored_rep(t, 0, due, 1).unwrap_or_default().to_string();
    assert_eq!(raw, "12/17/2026");
    crate::i18n::set_french(None);
    calc::functions::set_use_system_formats(true);
}

/// A file with encryption at rest asks for its encryption password (with
/// its hint); a wrong one is refused, the right one opens it. A schema
/// edit keeps the encryption and File › Save writes it encrypted again.
#[test]
fn encryption_password_dialog() {
    let bytes = include_bytes!("../../fmp12/tests/fixtures/ear/blank_abc.fmp12").to_vec();
    let mut app = App::default();
    app.open("Enc".into(), bytes);
    assert!(app.doc.is_none() && app.security.ear.is_some());
    let mut h = harness_for(app);
    h.run_steps(2);
    h.get_by_label(&format!("{} hintxyz", security_ui::t("Hint:")));
    let field = security_ui::t("Encryption password:");
    h.get_by_label(field).focus();
    h.get_by_label(field).type_text("wrong");
    h.run_steps(1);
    h.get_by_label(security_ui::t("Open")).click();
    h.run_steps(2);
    assert!(h.state().doc.is_none());
    h.get_by_label(security_ui::t("The encryption password is incorrect."));
    h.get_by_label(field).focus();
    h.get_by_label(field).type_text("abc");
    h.run_steps(1);
    h.get_by_label(security_ui::t("Open")).click();
    h.run_steps(3);
    assert!(h.state().security.ear.is_none());
    let d = h.state_mut().doc.as_mut().expect("opened");
    assert!(d.file.is_encrypted());
    d.db.add_table(&mut d.file, "Added").unwrap();
    assert!(d.file.is_encrypted());
    let plain = crate::saved_bytes(d, None).unwrap();
    let disk = d.file.to_disk(plain).unwrap();
    let back = fmp12::File::from_encrypted_bytes(disk, "abc").unwrap();
    assert!(
        fmp12::schema::tables(&back)
            .unwrap()
            .iter()
            .any(|t| t.name == "Added")
    );
}

/// File › Save an Encrypted Copy: the dialog checks its options; the copy
/// opens with its passphrase only and has the same records; the open file
/// stays plain. Get ( EncryptionState ) follows the file shown.
#[test]
fn encrypted_copy() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/charts.fmp12"
    ))
    .unwrap();
    let mut app = App::default();
    app.open("charts".into(), bytes);
    let mut h = harness_for(app);
    h.run_steps(2);
    assert_eq!(
        calc::functions::builtin_get("EncryptionState").map(|v| v.to_text()),
        Some("0".into())
    );
    h.state_mut().open_encrypt_copy();
    h.run_steps(2);
    for (label, text) in [
        ("Shared ID:", "sid42"),
        ("Encryption password:", "test123"),
        ("Confirm password:", "test12"),
        ("Password hint:", "the usual"),
    ] {
        h.get_by_label(security_ui::t(label)).focus();
        h.get_by_label(security_ui::t(label)).type_text(text);
        h.run_steps(1);
    }
    h.get_by_label(security_ui::t("Save")).click();
    h.run_steps(2);
    h.get_by_label(security_ui::t("The passwords do not match."));
    shot(&mut h, "ours_encrypted_copy_dialog");
    // The options as typed then fixed; the copy written as Save would
    // (Save itself opens the system's file dialog).
    let opts = {
        let p = h.state_mut().security.encrypt.as_mut().unwrap();
        p.confirm = "test123".into();
        security_ui::encrypt_options(p).unwrap()
    };
    let out = std::env::temp_dir().join("basecraft_ui_encrypted_copy.fmp12");
    let ctx = h.ctx.clone();
    h.state_mut()
        .save_copy_encrypted(&ctx, Some(opts), false, Some(out.clone()));
    let app = h.state();
    assert!(app.error.is_none(), "{:?}", app.error);
    let d = app.doc.as_ref().unwrap();
    assert!(!d.file.is_encrypted(), "the open file stays plain");
    let disk = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    assert!(fmp12::ear::is_encrypted(&disk));
    assert_eq!(fmp12::ear::hint(&disk).as_deref(), Some("the usual"));
    assert!(matches!(
        fmp12::File::from_encrypted_bytes(disk.clone(), "test12"),
        Err(fmp12::Error::EncryptionPassword)
    ));
    let back = fmp12::File::from_encrypted_bytes(disk, "test123").unwrap();
    assert_eq!(back.encryption().unwrap().shared_id, "sid42");
    let db = engine::Database::load(&back).unwrap();
    let records = |db: &engine::Database| {
        db.tables
            .iter()
            .map(|t| format!("{}{:?}", t.name, t.records))
            .collect::<Vec<_>>()
    };
    assert!(d.db.tables.iter().any(|t| !t.records.is_empty()));
    assert_eq!(records(&db), records(&d.db));
    // A shared ID over 32 characters is refused.
    let p = security_ui::EncryptCopy {
        shared_id: "x".repeat(33),
        ..Default::default()
    };
    assert!(security_ui::encrypt_options(&p).is_err());
    let p = security_ui::EncryptCopy {
        shared_id: "s".into(),
        password: "p".into(),
        confirm: "p".into(),
        ..Default::default()
    };
    assert!(security_ui::encrypt_options(&p).is_ok());
    // The copy, shown: Get ( EncryptionState ) is 1 and its shared ID.
    let mut app = App::default();
    app.open_file("copy".into(), back);
    let mut h = harness_for(app);
    h.run_steps(2);
    assert_eq!(
        calc::functions::builtin_get("EncryptionState").map(|v| v.to_text()),
        Some("1\rsid42".into())
    );
}

/// The containers of a file kept outside (base directory `Files/sec/`), as
/// `fmp12::containers::describe_external` gives them, store ids left out
/// (FMDeveloperTool numbers them anew), sorted.
fn external_layout(path: &std::path::Path, pw: &str) -> Vec<String> {
    let f = fmp12::File::open_encrypted(path, pw).unwrap();
    let base = path.parent().unwrap().join("Files/sec");
    let mut v: Vec<String> = fmp12::containers::describe_external(&f, &base)
        .unwrap()
        .into_iter()
        .map(|l| {
            let mut w: Vec<&str> = l.split(' ').collect();
            if w[1] != "field" {
                w.remove(1);
            }
            w.join(" ")
        })
        .collect();
    v.sort();
    v
}

/// What FMDeveloperTool `--enableEncryption` wrote for the file of
/// [`encrypted_copy_carries_external_storage`] (`tools/oracle/
/// fms_encrypt.sh`, test password test123): `describe_external` of its
/// output, store ids left out.
const FMS_ENCRYPTED: &[&str] = &[
    "129 blue.png flags=2 Secure/BD/36/000B529A/68B27429/D61E0AAB/1278_129 ccc6e65c705d32e805d9e72919ba29db",
    "129 field Photo Secure { fewer_folders: false }",
    "129 hello.txt flags=2 Secure/D3/6B/FBC82AA2/541F2A94/0E08CDD2/711D_129 c34789f5e91b9a04daf1214cbf6e59b0",
    "129 open1.txt flags=2 Secure/25/2A/B4DECA5E/E2840790/AE510534/A183_129 967acfdde67364e2530938c048a55699",
    "129 rand.bin flags=2 Secure/4A/99/52C71297/B44A9B96/4A641C4A/7ACA_129 87daa51868fc838745ddada9d6ed6201",
    "129 red.png flags=2 Secure/F9/48/A1304ED7/6CBE0618/4639685D/F578_129 9a866eecd60b4fb878738e16d4053441",
];
/// BaseCraft's copy with Keep Open Storage: open files stay where they
/// are, secure ones are re-keyed. (FMDeveloperTool `-keep_open_storage`
/// instead stores every container of this field anew as its options say,
/// open, in the folder of the field's folder calculation, which this
/// hand-made field lacks: all five files at `Files/sec/<name>`; FORMAT.md
/// §13.)
const KEEP_OPEN: &[&str] = &[
    "129 blue.png flags=0 T/Photo/blue.png ccc6e65c705d32e805d9e72919ba29db",
    "129 field Photo Open",
    "129 hello.txt flags=2 Secure/D3/6B/FBC82AA2/541F2A94/0E08CDD2/711D_129 c34789f5e91b9a04daf1214cbf6e59b0",
    "129 open1.txt flags=0 T/Photo/open1.txt 967acfdde67364e2530938c048a55699",
    "129 rand.bin flags=2 Secure/4A/99/52C71297/B44A9B96/4A641C4A/7ACA_129 87daa51868fc838745ddada9d6ed6201",
    "129 red.png flags=2 Secure/F9/48/A1304ED7/6CBE0618/4639685D/F578_129 9a866eecd60b4fb878738e16d4053441",
];

/// File › Save an Encrypted Copy… of a plain file whose container field
/// keeps open storage and older secure storage (flag 1, made by
/// FileMaker): the copy's files lie where FileMaker Server 26's
/// FMDeveloperTool `--enableEncryption` puts them for the same file, with
/// and without Keep Open Storage, and read back.
#[test]
fn encrypted_copy_carries_external_storage() {
    use fmp12::containers::{Storage, set_field_storage};
    let fix = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/secure/plain/"
    );
    // BASECRAFT_EAR_COPY_OUT: a folder to keep the files in (to check them
    // with tools/oracle/fms_check.sh).
    let keep = std::env::var_os("BASECRAFT_EAR_COPY_OUT");
    let root = keep.clone().map_or_else(
        || std::env::temp_dir().join(format!("basecraft-ear-ext-{}", std::process::id())),
        std::path::PathBuf::from,
    );
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("src");
    // The fixture's three secure files, its field set to open storage.
    let mut todo = vec![(
        std::path::PathBuf::from(format!("{fix}Files")),
        src.join("Files"),
    )];
    while let Some((a, b)) = todo.pop() {
        std::fs::create_dir_all(&b).unwrap();
        for e in std::fs::read_dir(&a).unwrap().flatten() {
            if e.path().is_dir() {
                todo.push((e.path(), b.join(e.file_name())));
            } else {
                std::fs::copy(e.path(), b.join(e.file_name())).unwrap();
            }
        }
    }
    let plain = fmp12::File::open(format!("{fix}sec.fmp12")).unwrap();
    let secure = Storage::Secure {
        fewer_folders: false,
    };
    let file =
        fmp12::File::from_bytes(set_field_storage(&plain, secure, Storage::Open).unwrap()).unwrap();
    let mut db = engine::Database::load(&file).unwrap();
    db.read_external_containers(&src);
    let (t, photo) = (db.tables[0].id, db.tables[0].fields[0].id);
    // A 5 × 2 blue PNG.
    let blue = "89504e470d0a1a0a0000000d49484452000000050000000208020000001f08810a0000000f49444154789c636060f88f8a50f900958a09f70e5345310000000049454e44ae426082";
    let blue: Vec<u8> = (0..blue.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&blue[i..i + 2], 16).unwrap())
        .collect();
    for (name, data) in [
        ("open1.txt", b"Open storage text one.\n".to_vec()),
        ("blue.png", blue),
    ] {
        let r = db.new_record(t).unwrap();
        db.insert_file(t, r, photo, 1, name, data);
    }
    let path = src.join("sec.fmp12");
    std::fs::write(&path, db.save(&file).unwrap()).unwrap();
    db.write_external_containers(&src).unwrap();
    let before = external_layout(&path, "");
    assert_eq!(before.len(), 6, "{before:?}");
    for (keep_open, want) in [(false, FMS_ENCRYPTED), (true, KEEP_OPEN)] {
        let mut app = App::default();
        app.open_path(&path);
        assert!(app.doc.is_some(), "{:?}", app.error);
        let out = root.join(format!("out{keep_open}"));
        std::fs::create_dir_all(&out).unwrap();
        let target = out.join("sec.fmp12");
        let enc = fmp12::new_encryption("test123", "", "basecraft").unwrap();
        let ctx = egui::Context::default();
        app.save_copy_encrypted(&ctx, Some(enc), keep_open, Some(target.clone()));
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(
            external_layout(&target, "test123"),
            want,
            "keep open: {keep_open}"
        );
        // The open file and its folder stay as they were.
        assert!(!app.doc.as_ref().unwrap().file.is_encrypted());
        assert_eq!(external_layout(&path, ""), before);
        // BaseCraft reads its own copy's containers back.
        let f = fmp12::File::open_encrypted(&target, "test123").unwrap();
        let mut back = engine::Database::load(&f).unwrap();
        back.read_external_containers(&out);
        let t = &back.tables[0];
        assert_eq!(t.containers.len(), 5);
        assert!(t.containers.values().all(|s| s.external_data.is_some()));
        // Without encryption again, as --removeEncryption: secure storage
        // gets new keys (flag 2 → 1) and lies where it did at first.
        assert_eq!(back.rekey_external_containers(false, true), Ok(true));
        let plain = out.join("plain");
        let bytes = back.save(&f).unwrap();
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("sec.fmp12"), bytes).unwrap();
        back.write_external_containers(&plain).unwrap();
        let again = external_layout(&plain.join("sec.fmp12"), "");
        if !keep_open {
            assert!(again.iter().all(|l| !l.contains("flags=2")), "{again:?}");
        } else {
            assert_eq!(again, before);
        }
    }
    if keep.is_none() {
        std::fs::remove_dir_all(&root).unwrap();
    }
}

/// Steps `h` as a web page `size` points wide and high before zoom: the
/// browser gives egui the canvas size divided by the zoom.
fn web_steps(h: &mut Harness<'_, App>, size: egui::Vec2, n: usize) {
    for _ in 0..n {
        let z = h.ctx.zoom_factor();
        h.set_size(size / z);
        h.step();
    }
}

/// A phone-sized web page: phone mode, one ☰ (Menu) button for the 11
/// menus, the layout zoomed to the screen width, no Layout mode.
#[test]
fn phone_mode_at_narrow_width() {
    let phone = egui::vec2(390.0, 800.0);
    let mut h = harness_for(shop_app());
    web_steps(&mut h, phone, 4);
    assert!(h.state().phone);
    assert!(h.state().fit_width);
    assert!(h.query_by_label(tr("File")).is_none());
    h.get_by_label("Menu").click();
    web_steps(&mut h, phone, 2);
    h.get_by_label(tr("File")).hover();
    web_steps(&mut h, phone, 2);
    shot(&mut h, "phone_menu");
    // Fit Width: the layout's width fills the screen but the margins.
    let w = h.state().doc.as_ref().unwrap().layouts[h.state().layout].width;
    let z = h.state().win.zoom;
    assert_eq!(z, ((366.0 / w as f32 * 100.0) as u32).clamp(25, 400));
    assert!(z < 100, "the test layout is wider than a phone");
    // Only the layout is scaled: the menu button keeps its touch size…
    h.key_press(egui::Key::Escape);
    web_steps(&mut h, phone, 2);
    assert_eq!(h.ctx.zoom_factor(), 1.0);
    assert!(h.get_by_label("Menu").rect().height() >= 30.0);
    // …and the fields are drawn and clicked scaled. Their accessibility
    // bounds are in the zoomed layer's own coordinates (egui's).
    let mut local: Vec<egui::Rect> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .filter(below_toolbar)
        .map(|n| n.rect())
        .collect();
    local.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let layers: Vec<egui::LayerId> = h.ctx.memory(|m| m.layer_ids().collect());
    let t = layers
        .into_iter()
        .find_map(|l| h.ctx.layer_transform_to_global(l))
        .expect("the zoomed layer");
    let at = t * local[0];
    assert!((at.width() - local[0].width() * z as f32 / 100.0).abs() < 0.5);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    h.hover_at(at.center());
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    web_steps(&mut h, phone, 3);
    assert!(h.ctx.memory(|m| m.focused()).is_some());
    shot(&mut h, "phone_field");
    h.key_press(egui::Key::Escape);
    web_steps(&mut h, phone, 2);
    h.state_mut().enter_layout();
    assert!(h.state().designer.is_none());
    // Wide again: the menu bar is back.
    h.key_press(egui::Key::Escape);
    web_steps(&mut h, egui::vec2(1060.0, 900.0), 3);
    assert!(!h.state().phone);
    assert!(h.query_by_label("Menu").is_none());
    assert!(h.query_by_label(tr("File")).is_some());
    // No file open: the Launch Center in one column.
    let mut h = harness_for(App::default());
    web_steps(&mut h, phone, 3);
    h.state_mut().launch.tab = Some(launch::Tab::Create);
    web_steps(&mut h, phone, 2);
    shot(&mut h, "phone_launch");
    assert!(h.state().phone);
}

/// APP-01: Edit › Cut, Copy, Paste, Clear and Select All are greyed with no
/// field active and act on the field being edited (Select All, then Cut,
/// empties it).
#[test]
fn edit_menu_acts_on_the_field_being_edited() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    {
        let app = h.state_mut();
        let d = app.doc.as_ref().unwrap();
        app.layout = d.layouts.iter().position(|l| l.name == "Invoices").unwrap();
    }
    h.run_steps(3);
    let item = |h: &Harness<'_, App>, label: &str| {
        h.get_all_by_role(egui::accesskit::Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with(label))
            })
            .map(|n| !n.accesskit_node().is_disabled())
    };
    h.get_by_label(tr("Edit")).click();
    h.run_steps(2);
    assert_eq!(item(&h, "Cut"), Some(false));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(invoices(&h, "ClientId"), ["1"]);
    // ClientId, the leftmost field.
    click_input(&mut h, 0);
    h.run_steps(2);
    for what in ["Select All", "Cut"] {
        h.get_by_label(tr("Edit")).click();
        h.run_steps(2);
        assert_eq!(item(&h, what), Some(true), "{what}");
        h.get_all_by_role(egui::accesskit::Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with(what))
            })
            .unwrap()
            .click();
        h.run_steps(3);
    }
    assert!(h.state_mut().commit());
    assert_eq!(invoices(&h, "ClientId"), [""]);
}

// ---- FND-07 Quick Find and FND-08 saved and recent finds ----

/// People (Name, Job), four records; the People layout shows Name
/// (object 100) and Job (object 101).
fn people_app() -> App {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("People").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    let text = |n: &str| FieldSpec::new(n, DataType::Text);
    let name = db.add_field(&mut file, t, &text("Name")).unwrap();
    let job = db.add_field(&mut file, t, &text("Job")).unwrap();
    for (n, j) in [
        ("Ada Lovelace", "Mathematician"),
        ("Alan Turing", "Professor"),
        ("Grace Hopper", "Admiral"),
        ("Barbara Liskov", "Professor"),
    ] {
        let r = db.new_record(t).unwrap();
        db.set_values(t, r, &[(name, n.into()), (job, j.into())]);
    }
    let to = db
        .occurrences
        .iter()
        .find(|o| o.name == "People")
        .unwrap()
        .id;
    let file = fmp12::File::from_bytes(db.save(&file).unwrap()).unwrap();
    let mut layouts = fmp12::layouts::layouts(&file).unwrap();
    let lay = layouts.iter_mut().find(|l| l.name == "People").unwrap();
    let top = lay.parts.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    for (n, f) in [name, job].into_iter().enumerate() {
        let left = 10.0 + 200.0 * n as f64;
        lay.objects.push(fmp12::layouts::LayoutObject {
            id: 100 + n as u64,
            kind: 1,
            bounds: fmp12::layouts::Bounds {
                top,
                left,
                bottom: top + 22.0,
                right: left + 190.0,
            },
            field: Some((0x104000 | to as u64, f as u64, 1)),
            ..Default::default()
        });
    }
    let bytes = fmp12::save::save_layouts(&file, &layouts).unwrap();
    let mut app = App::default();
    app.open("People".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "People").unwrap();
    app
}

/// The Name of each record of the found set.
fn people(h: &mut Harness<'_, App>) -> Vec<String> {
    let app = h.state_mut();
    let t = app.table().unwrap();
    let found = app.found(t).clone();
    let d = app.doc.as_ref().unwrap();
    let f = d.db.table(t).unwrap().field_by_name("Name").unwrap().id;
    found
        .iter()
        .map(|&r| d.db.value(t, r, f).to_text())
        .collect()
}

/// A field id of People.
fn people_field(h: &Harness<'_, App>, name: &str) -> u32 {
    let app = h.state();
    let d = app.doc.as_ref().unwrap();
    let t = app.table().unwrap();
    d.db.table(t).unwrap().field_by_name(name).unwrap().id
}

/// The text inputs of the status toolbar (record number, Quick Find),
/// left to right.
fn toolbar_inputs(h: &Harness<'_, App>) -> Vec<egui::Pos2> {
    let mut v: Vec<egui::Pos2> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .filter(|n| !below_toolbar(n))
        .map(|n| n.rect().center())
        .collect();
    v.sort_by(|a, b| a.x.total_cmp(&b.x));
    v
}

fn fr_en(fr: &'static str, en: &'static str) -> &'static str {
    if i18n::french() { fr } else { en }
}

/// FND-07: the Browse toolbar's Quick Find box searches the layout's
/// fields (word starts, every word); 401 keeps the found set and shows
/// the no-records alert; a layout with Quick Find off has no box.
#[test]
fn quick_find_in_toolbar() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    let boxes = toolbar_inputs(&h);
    assert_eq!(boxes.len(), 2, "record number and Quick Find");
    h.hover_at(boxes[1]);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: boxes[1],
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(2);
    h.event(egui::Event::Text("prof".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(people(&mut h), ["Alan Turing", "Barbara Liskov"]);
    shot(&mut h, "fnd07_quick_find");
    // Every word must match, in any field: "prof bar" is Liskov only.
    h.state_mut().quick_find("prof bar");
    h.run_steps(2);
    assert_eq!(people(&mut h), ["Barbara Liskov"]);
    // No match: the alert, and the found set stays.
    h.state_mut().quick_find("zzz");
    h.run_steps(2);
    assert_eq!(people(&mut h), ["Barbara Liskov"]);
    assert_eq!(h.state().messages.len(), 1);
    h.state_mut().messages.clear();
    // Empty text (400): nothing changes, no alert.
    h.state_mut().quick_find("  ");
    assert_eq!(people(&mut h), ["Barbara Liskov"]);
    assert!(h.state().messages.is_empty());
    // « Activer la recherche rapide » off: the box goes.
    {
        let a = h.state_mut();
        let li = a.layout;
        a.doc.as_mut().unwrap().layouts[li].options |= fmp12::layouts::setup::NO_QUICK_FIND;
    }
    h.run_steps(2);
    assert_eq!(toolbar_inputs(&h).len(), 1);
}

/// LAY-06 v1.7 §2.5 (V26–V27): Arrange › Rotate turns a 120 × 30 text a
/// quarter clockwise (2700, bounds swapped about the centre); it is drawn
/// turned in Layout mode, Browse and Preview (`BASECRAFT_SHOTS`).
#[test]
fn rotated_text_drawn_turned() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    h.state_mut().enter_layout();
    h.run_steps(3);
    let style = fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_TEXT);
    let top = designer(&h)
        .layout
        .parts
        .iter()
        .find(|p| p.kind == 4)
        .unwrap()
        .top;
    let text = fmp12::layouts::LayoutObject {
        kind: 2,
        bounds: fmp12::layouts::Bounds {
            top: top + 60.0,
            left: 30.0,
            bottom: top + 90.0,
            right: 150.0,
        },
        style_raw: style.encode().encode(),
        text: Some("ROT ABC".into()),
        ..Default::default()
    };
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.paste_objects(vec![text], 0.0);
    ds.rotate();
    h.run_steps(3);
    shot(&mut h, "lay06_rotated_layout");
    h.get_by_label(tr("Exit Layout")).click();
    h.run_steps(6);
    h.get_by_label(tr("Save")).click();
    h.run_steps(3);
    let d = h.state().doc.as_ref().unwrap();
    let o = d.layouts[h.state().layout]
        .objects
        .iter()
        .find(|o| o.text.as_deref() == Some("ROT ABC"))
        .unwrap();
    assert_eq!(fmstore::themes::style_rotation(&o.style_raw), 2700);
    let b = &o.bounds;
    assert_eq!(
        (b.top, b.left, b.bottom, b.right),
        (top + 15.0, 75.0, top + 135.0, 105.0)
    );
    shot(&mut h, "lay06_rotated_browse");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    shot(&mut h, "lay06_rotated_preview");
}

/// LAY-06 v1.8 V30: a field rotated once (Job, 190 × 22 turned to
/// 22 × 190) takes clicks in its rotated rectangle only; while edited it
/// is a horizontal box of its unrotated size at the rotated rectangle's
/// top-left; committed, it is drawn turned again.
#[test]
fn rotated_field_clicks_and_editing() {
    let mut app = people_app();
    {
        let li = app.layout;
        let lay = &mut app.doc.as_mut().unwrap().layouts[li];
        let o = lay.objects.iter_mut().find(|o| o.id == 101).unwrap();
        let style = fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_FIELD);
        o.style_raw = fmstore::themes::with_rotation(&style.encode().encode(), 2700);
        let b = &mut o.bounds;
        let t = fmstore::layouts::Bounds {
            top: b.top + 150.0,
            left: b.left,
            bottom: b.bottom + 150.0,
            right: b.right,
        }
        .quarter_turn();
        (b.top, b.left, b.bottom, b.right) = (t.top, t.left, t.bottom, t.right);
    }
    let mut h = harness_for(app);
    h.run_steps(3);
    let node = |h: &Harness<'_, App>| h.get_by_label("People::Job").rect();
    let click = |h: &mut Harness<'_, App>, at: egui::Pos2| {
        h.hover_at(at);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.run_steps(3);
    };
    // Not edited: drawn turned in its unrotated frame about the centre.
    let frame = node(&h);
    let c = frame.center();
    assert!((frame.width() - 190.0).abs() < 1.0, "{frame:?}");
    let rotated = egui::Rect::from_center_size(c, egui::vec2(frame.height(), frame.width()));
    // Inside the unrotated frame only: nothing entered.
    click(&mut h, c + egui::vec2(70.0, 0.0));
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    // Inside the rotated rectangle only: the field is entered.
    click(&mut h, c + egui::vec2(0.0, 70.0));
    assert!(h.ctx.memory(|m| m.focused()).is_some());
    let ed = node(&h);
    assert!((ed.min - rotated.min).length() < 1.0, "{ed:?} {rotated:?}");
    assert!((ed.size() - frame.size()).length() < 1.0, "{ed:?}");
    shot(&mut h, "lay06_rotated_field_editing");
    h.event(egui::Event::Text("ABCDEF".into()));
    h.run_steps(2);
    assert!(h.state_mut().commit_record());
    h.run_steps(3);
    let job = people_field(&h, "Job");
    let app = h.state();
    let t = app.table().unwrap();
    let v = app.doc.as_ref().unwrap().db.value(t, 0, job).to_text();
    assert!(v.contains("ABCDEF"), "{v}");
    // Out of the field: drawn turned again.
    h.ctx.memory_mut(|m| {
        if let Some(f) = m.focused() {
            m.surrender_focus(f);
        }
    });
    h.run_steps(3);
    assert_eq!(node(&h).center(), c);
    shot(&mut h, "lay06_rotated_field_committed");
    // LAY-06 v1.9 V32: the insertion point is placed as if the click were
    // in the horizontal box: on its line before the nearest character,
    // below it at the end.
    {
        let app = h.state_mut();
        let t = app.table().unwrap();
        let d = app.doc.as_mut().unwrap();
        d.db.set_values(t, 0, &[(job, "ABCDEF".into())]);
    }
    let caret = |h: &mut Harness<'_, App>, at: egui::Pos2| {
        click(h, at);
        let id = h.ctx.memory(|m| m.focused()).unwrap();
        let st = egui::TextEdit::load_state(&h.ctx, id).unwrap();
        let i = st.cursor.char_range().unwrap().primary.index.0;
        h.ctx.memory_mut(|m| m.surrender_focus(id));
        h.run_steps(3);
        i
    };
    let line = rotated.top() + frame.height() / 2.0;
    let first = caret(&mut h, egui::pos2(rotated.left() + 1.0, line));
    let second = caret(&mut h, egui::pos2(rotated.left() + 18.0, line));
    let below = caret(&mut h, egui::pos2(rotated.center().x, rotated.top() + 60.0));
    assert!(
        first <= 1 && second > first && second <= 3,
        "{first} {second}"
    );
    assert_eq!(below, 6);
}

/// FND-07 §2.1, §2.5: Inspector › Data › Behavior « Include field for
/// Quick Find » cleared on Job (stored as 8.1 bit 8000, one « Formatage »
/// undo step; saved selected, Job carries 00400000, LAY-06 v1.7), « Reset Quick Find » with its
/// question; once saved, "prof" no longer finds the professors.
#[test]
fn quick_find_excluded_field() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    h.state_mut().quick_find("prof");
    assert_eq!(people(&mut h).len(), 2);
    h.state_mut().show_all();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    h.state_mut().designer.as_mut().unwrap().select([101]);
    h.run_steps(2);
    h.get_by_label(tr("Data")).click();
    h.run_steps(2);
    let job = |h: &Harness<'_, App>| {
        let o = designer(h).layout.objects.iter().find(|o| o.id == 101);
        let o = o.unwrap();
        o.field_flags & 0x8000 != 0
    };
    let include = layout_setup::t("Include field for Quick Find");
    h.get_by_label(include).click();
    h.run_steps(2);
    assert!(job(&h));
    shot(&mut h, "fnd07_inspector_behavior");
    // One « Formatage » step (APP-04).
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps, (Some(fmstore::undo::Action::Format), None));
    // Reset Quick Find: the question, Yes includes Job again.
    h.get_by_label(layout_setup::t("Reset Quick Find")).click();
    h.run_steps(2);
    h.get_by_label(fr_en(
        fmstore::runtime::quickfind::RESET_PROMPT,
        "Reset the Quick Find setting of all fields on this layout to the default? (Locked fields cannot be reset.)",
    ));
    h.get_by_label(layout_setup::t("Yes")).click();
    h.run_steps(2);
    assert!(!job(&h));
    // Excluded again, and saved.
    h.get_by_label(include).click();
    h.run_steps(2);
    h.get_by_label(tr("Exit Layout")).click();
    h.run_steps(6);
    h.get_by_label(tr("Save")).click();
    h.run_steps(3);
    assert!(h.state().designer.is_none());
    // LAY-06 v1.7 (V24): saved from layout mode, the selected object (and
    // only it) carries 00400000.
    let d = h.state().doc.as_ref().unwrap();
    let sel: Vec<u64> = d
        .layouts
        .iter()
        .find(|l| l.objects.iter().any(|o| o.id == 101))
        .unwrap()
        .objects
        .iter()
        .filter(|o| o.options & 0x0040_0000 != 0)
        .map(|o| o.id)
        .collect();
    assert_eq!(sel, [101]);
    h.state_mut().quick_find("prof");
    h.run_steps(2);
    assert_eq!(people(&mut h).len(), 4, "401: the found set stays");
    assert_eq!(h.state().messages.len(), 1);
    h.state_mut().quick_find("alan");
    assert_eq!(people(&mut h), ["Alan Turing"]);
}

/// Find mode on Name = `text`, performed.
fn find_name(h: &mut Harness<'_, App>, text: &str) {
    let name = people_field(h, "Name");
    let app = h.state_mut();
    app.enter_find();
    app.request = [(name, text.to_string())].into_iter().collect();
    app.perform_find();
    h.run_steps(2);
}

/// Opens Records › Saved Finds.
fn saved_finds_menu(h: &mut Harness<'_, App>) {
    h.get_by_label(tr("Records")).click();
    h.run_steps(2);
    h.get_by_label(browse::t("Saved Finds")).click();
    h.run_steps(2);
}

/// Opens Records › Saved Finds and its submenu `sub`.
fn saved_finds_sub(h: &mut Harness<'_, App>, sub: &str) {
    saved_finds_menu(h);
    h.get_all_by_label(sub)
        .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
        .click();
    h.run_steps(2);
}

/// FND-08: finds go to Records › Saved Finds › Recent Finds (in the
/// file, newest first); one runs again from there; « Clear Recent
/// Finds » empties the menu, and it stays empty after a restart (v1.2).
#[test]
fn find_appears_in_recent_finds() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    find_name(&mut h, "ada");
    find_name(&mut h, "grace");
    assert_eq!(people(&mut h), ["Grace Hopper"]);
    let finds = |h: &Harness<'_, App>| {
        let d = h.state().doc.as_ref().unwrap();
        fmstore::savedfinds::read_finds(d.file.bytes()).unwrap()
    };
    assert_eq!(finds(&h).recent.len(), 2);
    saved_finds_sub(&mut h, fr_en("Recherches récentes", "Recent Finds"));
    shot(&mut h, "fnd08_recent_finds");
    let ada = h.get_by_label("ada").rect().top();
    assert!(h.get_by_label("grace").rect().top() < ada, "newest first");
    h.get_by_label("ada").click();
    h.run_steps(3);
    assert_eq!(people(&mut h), ["Ada Lovelace"]);
    assert_eq!(h.state().finds_menu().recent[0].1, "ada");
    assert_eq!(finds(&h).finds.len(), 2, "not duplicated");
    // Clear Recent Finds: the menu empties, the file keeps them.
    let before = finds(&h);
    let path = std::env::temp_dir().join("bc_fnd08_v12.fmp12");
    h.state_mut().doc.as_mut().unwrap().path = Some(path.clone());
    saved_finds_menu(&mut h);
    h.get_by_label(fr_en(
        "Effacer toutes les recherches récentes",
        "Clear Recent Finds",
    ))
    .click();
    h.run_steps(2);
    assert!(h.state().finds_menu().recent.is_empty());
    assert_eq!(finds(&h), before);
    // Kept by File › Save (the bytes written).
    let bytes = saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let back = fmstore::savedfinds::read_finds(&bytes).unwrap();
    assert_eq!(back.recent, before.recent);
    // FND-08 v1.2 §2.7: the same file opened again (as after a restart):
    // still cleared. The menu holds 10 entries.
    let mut again = App::default();
    again.open_more("People".into(), bytes);
    again.doc.as_mut().unwrap().path = Some(path);
    again.load_cleared_finds();
    assert!(again.finds_menu().recent.is_empty());
    assert_eq!(fmstore::savedfinds::SHOWN, 10);
}

/// FND-08 §2.3: Save Current Find… proposes the find's label as the
/// name; the saved find runs again from the menu (its entry moves to the
/// top of the recent finds) and shows in Edit Saved Finds.
#[test]
fn save_and_rerun_saved_find() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    let name = people_field(&h, "Name");
    let job = people_field(&h, "Job");
    {
        let app = h.state_mut();
        app.enter_find();
        app.request = [(name, "a".to_string()), (job, "prof".to_string())]
            .into_iter()
            .collect();
        app.perform_find();
    }
    h.run_steps(2);
    assert_eq!(people(&mut h), ["Alan Turing"]);
    saved_finds_menu(&mut h);
    h.get_by_label(fr_en(
        "Enregistrer la recherche active…",
        "Save Current Find…",
    ))
    .click();
    h.run_steps(3);
    assert_eq!(h.state().m5.save_name.as_deref(), Some("a ET prof"));
    shot(&mut h, "fnd08_save_dialog");
    h.get_by_label(browse::t("Save")).click();
    h.run_steps(2);
    h.state_mut().show_all();
    h.run_steps(2);
    saved_finds_sub(&mut h, browse::t("Saved Finds"));
    h.get_by_label("a ET prof").click();
    h.run_steps(3);
    assert_eq!(people(&mut h), ["Alan Turing"]);
    let d = h.state().doc.as_ref().unwrap();
    let f = fmstore::savedfinds::read_finds(d.file.bytes()).unwrap();
    let saved = f.saved().next().unwrap().id;
    assert_eq!(
        f.recent.last(),
        Some(&saved),
        "moved to the top, not copied"
    );
    assert_eq!(f.finds.len(), 2);
    // Edit Saved Finds…: the row and its summary.
    saved_finds_menu(&mut h);
    h.get_by_label(fr_en(
        "Modifier les recherches enregistrées…",
        "Edit Saved Finds…",
    ))
    .click();
    h.run_steps(3);
    h.get_by_label("People::Name: [ a ] ET Job: [ prof ]");
    shot(&mut h, "fnd08_manager");
    h.get_by_label(browse::t("OK")).click();
    h.run_steps(2);
    assert!(h.state().m5.finds_manager.is_none());
}

/// The text box labelled `label` (its caption has the same name).
fn text_input<'a>(h: &'a Harness<'_, App>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_all_by_label(label)
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::TextInput)
        .unwrap()
}

/// FND-08 v1.1 F20–F22: a find on Name = `a` proposes `a`; saved as
/// `SF1`, the manager shows `People::Name: [ a ]`; its *Modifier…* ›
/// *Avancées…* lists one request (*Rechercher des enregistrements* |
/// `People::Name: [a]`), whose *Modifier…* opens « Modifier une requête
/// de recherche »; a changed criterion goes back into the saved find.
#[test]
fn saved_find_request_editor() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    let name = people_field(&h, "Name");
    {
        let app = h.state_mut();
        app.enter_find();
        app.request = [(name, "a".to_string())].into_iter().collect();
        app.perform_find();
    }
    h.run_steps(2);
    // F20: the proposed name is the criteria text.
    saved_finds_menu(&mut h);
    h.get_by_label(fr_en(
        "Enregistrer la recherche active…",
        "Save Current Find…",
    ))
    .click();
    h.run_steps(3);
    assert_eq!(h.state().m5.save_name.as_deref(), Some("a"));
    h.state_mut().m5.save_name = Some("SF1".into());
    h.run_steps(1);
    h.get_by_label(browse::t("Save")).click();
    h.run_steps(2);
    saved_finds_menu(&mut h);
    h.get_by_label(fr_en(
        "Modifier les recherches enregistrées…",
        "Edit Saved Finds…",
    ))
    .click();
    h.run_steps(3);
    h.get_by_label("People::Name: [ a ]");
    // F21: Modifier… › Avancées… › « Requêtes de recherche ».
    h.get_by_label("SF1").click();
    h.run_steps(2);
    h.get_by_label(browse::t("Edit…")).click();
    h.run_steps(3);
    assert_eq!(h.state().m5.save_name.as_deref(), Some("SF1"));
    h.get_by_label(browse::t("Advanced…")).click();
    h.run_steps(3);
    assert!(h.state().m5.find_requests.is_some());
    h.get_by_label(browse::t("Action"));
    h.get_by_label("People::Name: [a]");
    h.get_by_label(browse::t("Find Records")).click();
    h.run_steps(2);
    shot(&mut h, "fnd08_find_requests");
    // F22: Modifier… › « Modifier une requête de recherche ».
    h.get_all_by_label(browse::t("Edit…"))
        .last()
        .unwrap()
        .click();
    h.run_steps(3);
    let editing = |h: &Harness<'_, App>| {
        h.state()
            .m5
            .find_requests
            .as_ref()
            .is_some_and(|e| e.edit.is_some())
    };
    assert!(editing(&h));
    h.get_by_label(browse::t("Edit Find Request"));
    h.get_by_label(browse::t("Action:"));
    h.get_by_label(browse::t("Field"));
    h.get_by_label(browse::t("Find records when:"));
    h.get_by_label(browse::t("Insert Operator"));
    h.get_by_label(browse::t("Add"));
    h.get_by_label(browse::t("Change"));
    assert!(h.get_all_by_label(browse::t("Repetition:")).count() >= 2);
    if i18n::french() {
        h.get_by_label("Ce panneau permet de créer ou de modifier une requête de rech., utilisée pour la recherche ou l'exclusion d'enregistrements. Vous pouvez spécifier des critères pour une ou plusieurs rubriques dans une même requête de recherche et inclure des variables.");
    }
    // The occurrence's fields, and the criterion: People::Name | a.
    h.get_by_label("Job");
    // (The layout's field is named so too, under the dialog.)
    h.get_all_by_label("People::Name").last().unwrap().click();
    h.run_steps(2);
    shot(&mut h, "fnd08_edit_find_request");
    text_input(&h, browse::t("Criteria:")).click();
    h.run_steps(2);
    h.event(egui::Event::Text("*".into()));
    h.run_steps(2);
    h.get_by_label(browse::t("Change")).click();
    h.run_steps(2);
    h.get_by_label("a*");
    h.get_all_by_label(browse::t("OK")).last().unwrap().click();
    h.run_steps(3);
    assert!(!editing(&h));
    h.get_by_label("People::Name: [a*]");
    h.get_all_by_label(browse::t("OK")).last().unwrap().click();
    h.run_steps(3);
    assert!(h.state().m5.find_requests.is_none());
    h.get_by_label(browse::t("Save")).click();
    h.run_steps(3);
    let d = h.state().doc.as_ref().unwrap();
    let f = fmstore::savedfinds::read_finds(d.file.bytes()).unwrap();
    let saved: Vec<_> = f.saved().collect();
    assert_eq!(saved.len(), 1, "edited in place, not copied");
    assert_eq!(saved[0].name.as_deref(), Some("SF1"));
    assert_eq!(saved[0].requests[0].criteria[0].1, "a*");
    h.get_by_label("People::Name: [ a* ]");
}

/// FND-08 v1.1 F23: Quick Find `a` then `b`; the magnifier's menu reads
/// *Recherches récentes* (greyed), `b`, `a`, a separator, *Effacer les
/// recherches récentes*. The quick finds are not recent finds (§2.2) and
/// the file gets no find entry.
#[test]
fn quick_find_history() {
    let mut h = harness_for(people_app());
    h.run_steps(3);
    h.state_mut().quick_find("a");
    h.state_mut().quick_find("b");
    h.run_steps(2);
    assert_eq!(h.state().bar.quick_history, ["b", "a"]);
    h.get_by_label(toolbar::tx("Quick Find magnifier")).click();
    h.run_steps(2);
    let y = |h: &Harness<'_, App>, l: &str| h.get_by_label(l).rect().top();
    let heading = y(&h, toolbar::tx("Recent Finds"));
    let clear = y(
        &h,
        fr_en("Effacer les recherches récentes", "Clear Recent Searches"),
    );
    let (b, a) = (y(&h, "b"), y(&h, "a"));
    assert!(
        heading < b && b < a && a < clear,
        "{heading} {b} {a} {clear}"
    );
    shot(&mut h, "fnd08_quick_find_history");
    // Choosing an entry runs it again (🔸): `a` moves to the top.
    h.get_by_label("a").click();
    h.run_steps(2);
    assert_eq!(h.state().bar.quick, "a");
    assert_eq!(h.state().bar.quick_history, ["a", "b"]);
    let d = h.state().doc.as_ref().unwrap();
    let f = fmstore::savedfinds::read_finds(d.file.bytes()).unwrap();
    assert!(f.finds.is_empty() && f.recent.is_empty());
    h.get_by_label(toolbar::tx("Quick Find magnifier")).click();
    h.run_steps(2);
    h.get_by_label(fr_en(
        "Effacer les recherches récentes",
        "Clear Recent Searches",
    ))
    .click();
    h.run_steps(2);
    assert!(h.state().bar.quick_history.is_empty());
}

/// A fresh temporary folder for the saving tests.
fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bc_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The Invoices sizes of the file on disk at `p`.
/// Read from a copy in its own folder: the file is written in place and
/// has flag `00` while open, so opening it again would run the unclean
/// opening check (and log) next to it.
fn sizes_on_disk(p: &std::path::Path) -> Vec<String> {
    let owner = p.parent().and_then(|d| d.file_name()).unwrap();
    let peek = temp_dir(&format!("peek_{}", owner.to_string_lossy())).join("Shop.fmp12");
    std::fs::copy(p, &peek).unwrap();
    let mut a = App::default();
    a.open_path(&peek);
    let db = &a.doc.as_ref().expect("reopened").db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    let f = t.field_by_name("Size").unwrap().id;
    (0..t.records.len())
        .map(|r| db.value(t.id, r, f).to_text())
        .collect()
}

/// STO-05 §2.2: a file opened from disk is written at each commit, with
/// no Save; an open record writes nothing; File › Close writes the
/// record it commits and asks nothing.
#[test]
fn commits_reach_the_disk_without_save() {
    let dir = temp_dir("autosave");
    let p = dir.join("Shop.fmp12");
    let shop = shop_app();
    let d = shop.doc.as_ref().unwrap();
    std::fs::write(&p, saved_bytes(d, None).unwrap()).unwrap();
    let mut app = App::default();
    app.open_path(&p);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Invoices").unwrap();
    let mut h = harness_for(app);
    h.run_steps(3);
    // Typed, not committed: nothing written.
    retype(&mut h, 2, "S");
    h.run_steps(2);
    assert!(h.state().editing.is_some());
    assert_eq!(sizes_on_disk(&p), ["M"]);
    // Committed: on disk at once.
    assert!(h.state_mut().commit_record());
    h.run_steps(2);
    assert!(!h.state().dirty, "{:?}", h.state().error);
    assert_eq!(sizes_on_disk(&p), ["S"]);
    // Edited again, then File › Close: no question, the edit is kept.
    retype(&mut h, 2, "L");
    h.run_steps(2);
    menu(&mut h, "File", "Close");
    h.run_steps(2);
    assert!(h.state().doc.is_none(), "closed without a question");
    assert_eq!(sizes_on_disk(&p), ["L"]);
    // No temporary file left next to it.
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(left.len(), 1, "{left:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A file that was never saved cannot be written by itself: File › Close
/// asks (🔸 Save / Don't Save / Cancel).
#[test]
fn closing_a_new_file_asks() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    retype(&mut h, 2, "S");
    h.run_steps(2);
    menu(&mut h, "File", "Close");
    h.run_steps(2);
    assert!(
        h.state().doc.is_some(),
        "a new file's changes are not dropped"
    );
    assert!(h.state().ask_close);
    h.get_by_label(&i18n::close_file_question("Shop"));
    // Cancel: the file stays open with its changes.
    h.get_all_by_label(tr("Cancel")).last().unwrap().click();
    h.run_steps(2);
    assert!(h.state().doc.is_some());
    assert!(h.state().dirty);
    // Again, Don't Save: closed.
    menu(&mut h, "File", "Close");
    h.run_steps(2);
    h.get_by_label(tr("Don't Save")).click();
    h.run_steps(2);
    assert!(h.state().doc.is_none());
}

/// A read-only file is not overwritten: the commit's write fails, and
/// File › Close asks instead of dropping the edit.
#[test]
fn read_only_file_asks_on_close() {
    let dir = temp_dir("readonly");
    let p = dir.join("Shop.fmp12");
    let shop = shop_app();
    let bytes = saved_bytes(shop.doc.as_ref().unwrap(), None).unwrap();
    std::fs::write(&p, &bytes).unwrap();
    let mut perm = std::fs::metadata(&p).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&p, perm.clone()).unwrap();
    let mut app = App::default();
    app.open_path(&p);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Invoices").unwrap();
    let mut h = harness_for(app);
    h.run_steps(3);
    retype(&mut h, 2, "S");
    assert!(h.state_mut().commit_record());
    h.run_steps(2);
    assert!(h.state().write_failed);
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
    menu(&mut h, "File", "Close");
    h.run_steps(2);
    assert!(h.state().ask_close);
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&p, perm).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// The Shop fixture written to `name`/Shop.fmp12, flag `AC`.
fn shop_on_disk(name: &str) -> (std::path::PathBuf, std::path::PathBuf, Vec<u8>) {
    let dir = temp_dir(name);
    let p = dir.join("Shop.fmp12");
    let shop = shop_app();
    let bytes = saved_bytes(shop.doc.as_ref().unwrap(), None).unwrap();
    assert_eq!(bytes[0x800], 0xAC);
    std::fs::write(&p, &bytes).unwrap();
    (dir, p, bytes)
}

/// STO-05: an autosave writes the open file itself, in place (a handle
/// opened before sees the new bytes; no temporary file), flag `00` while
/// it is open, `AC` once closed, and it reopens with the edit.
#[test]
fn saves_in_place_by_default() {
    use std::io::{Read, Seek};
    let (dir, p, bytes) = shop_on_disk("inplace");
    let mut held = std::fs::File::open(&p).unwrap();
    let mut app = App::default();
    app.open_path(&p);
    let (tid, f) = {
        let t = &app.doc.as_ref().unwrap().db.tables[0];
        (t.id, t.field_by_name("Name").unwrap().id)
    };
    let d = app.doc.as_mut().unwrap();
    assert!(!d.db.tables[0].records.is_empty());
    d.db.set_values(tid, 0, &[(f, "in place".into())]);
    app.editing = Some((tid, 0));
    app.dirty = true;
    assert!(app.commit_record());
    app.flush();
    assert!(!app.dirty, "{:?}", app.error);
    let now = std::fs::read(&p).unwrap();
    assert_ne!(now, bytes);
    assert_eq!(now[0x800], 0, "flag 00 while open");
    let mut seen = Vec::new();
    held.rewind().unwrap();
    held.read_to_end(&mut seen).unwrap();
    assert_eq!(seen, now, "the same file was rewritten");
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["Shop.fmp12"]);
    drop(held);
    drop(app);
    let end = std::fs::read(&p).unwrap();
    assert_eq!(end[0x800], 0xAC, "closed cleanly");
    let mut app = App::default();
    app.open_path(&p);
    let t = &app.doc.as_ref().unwrap().db.tables[0];
    assert_eq!(
        t.records[0].values.get(&f).map(String::as_str),
        Some("in place")
    );
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// Another program changes the open file: a commit is refused, its bytes
/// stay, and Save asks for a name; the edit goes there.
#[test]
fn file_changed_by_another_program() {
    let (dir, p, _) = shop_on_disk("changed");
    let mut app = App::default();
    app.open_path(&p);
    let set = |app: &mut App, v: &str| {
        let d = app.doc.as_mut().unwrap();
        let t = &d.db.tables[0];
        let (tid, f) = (t.id, t.field_by_name("Name").unwrap().id);
        d.db.set_values(tid, 0, &[(f, v.into())]);
        app.dirty = true;
        app.flush();
    };
    let mut other = App::default();
    other.open_path(&p);
    set(&mut other, "theirs");
    assert!(!other.dirty, "{:?}", other.error);
    // While the other one holds the file, then once it is closed.
    for held in [true, false] {
        if !held {
            other = App::default();
        }
        let theirs = std::fs::read(&p).unwrap();
        app.write_failed = false;
        set(&mut app, "mine");
        assert!(app.dirty && app.write_failed && app.error.is_some());
        assert!(std::fs::read(&p).unwrap() == theirs, "overwritten");
    }
    drop(other);
    let theirs = std::fs::read(&p).unwrap();
    let new = dir.join("Mine.fmp12");
    launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(new.clone()));
    app.save(&egui::Context::default());
    assert!(!app.dirty, "{:?}", app.error);
    assert!(new.exists() && std::fs::read(&p).unwrap() == theirs);
    // Its own later commits, in place and across a close, are not refused.
    set(&mut app, "again");
    app.disk.close();
    set(&mut app, "and again");
    assert!(!app.dirty, "{:?}", app.error);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// A copy (a clone has no records) or a new database never replaces a file
/// that a window has open.
#[test]
fn open_files_are_not_replaced() {
    let (dir, p, bytes) = shop_on_disk("onto_itself");
    let mut app = App::default();
    app.open_path(&p);
    let second = dir.join("Second.fmp12");
    std::fs::write(&second, &bytes).unwrap();
    app.open_path(&second);
    assert_eq!(app.others.len(), 1);
    let ctx = egui::Context::default();
    let mut targets = vec![p.clone(), dir.join(".").join("Shop.fmp12"), second.clone()];
    if cfg!(windows) {
        targets.push(dir.join("SHOP.FMP12"));
    }
    for t in targets {
        app.save_to(&ctx, true, Some(t.clone()), CopyKind::Clone, true);
        assert!(app.error.take().is_some(), "{}", t.display());
        assert!(app.create_blank_at(&t).is_err(), "{}", t.display());
        assert!(std::fs::read(&p).unwrap() == bytes);
        assert!(std::fs::read(&second).unwrap() == bytes);
    }
    // Nor do exported records, which FileMaker's format is offered for.
    app.open_export();
    let mut ex = app.m8.export.take().unwrap();
    for t in [&p, &second] {
        launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(t.clone()));
        app.write_export(&ctx, &mut ex);
        assert!(app.error.take().is_some(), "{}", t.display());
        assert!(std::fs::read(t).unwrap() == bytes);
    }
    let copy = dir.join("Copy.fmp12");
    app.save_to(&ctx, true, Some(copy.clone()), CopyKind::Clone, true);
    assert!(app.error.is_none() && copy.exists());
    // A file waiting for its encryption password is open too.
    let enc = include_bytes!("../../fmp12/tests/fixtures/ear/blank_abc.fmp12");
    std::fs::write(&copy, enc).unwrap();
    app = App::default();
    app.open_path(&copy);
    assert!(app.doc.is_none() && app.security.ear.is_some());
    assert!(app.create_blank_at(&copy).is_err());
    assert!(std::fs::read(&copy).unwrap() == enc);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// A commit cut after some of its pages, through the app's open path: the
/// file opens without a message on the state before the commit, is whole on
/// the disk again, and its journal is gone.
#[test]
fn a_cut_commit_is_undone_at_opening() {
    use fmstore::session::{FileIo, PageIo, Session, journal_path};
    use std::io;
    struct Cut(FileIo, usize);
    impl PageIo for Cut {
        fn read_all(&mut self) -> io::Result<Vec<u8>> {
            self.0.read_all()
        }
        fn write_page(&mut self, n: u32, page: &[u8]) -> io::Result<()> {
            self.1 = self.1.checked_sub(1).ok_or(io::ErrorKind::Other)?;
            self.0.write_page(n, page)
        }
        fn set_page_count(&mut self, _: usize) -> io::Result<()> {
            Err(io::ErrorKind::Other.into())
        }
        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }
        fn write_journal(&mut self, journal: &[u8]) -> io::Result<()> {
            self.0.write_journal(journal)
        }
    }
    let (dir, p, bytes) = shop_on_disk("cut_commit");
    let mut s = Session::open(Cut(FileIo::open(&p).unwrap(), 3)).unwrap();
    let r = s.commit(|f| {
        for page in f.chunks_mut(4096).skip(2) {
            page[0x30] ^= 1;
        }
        Ok::<_, ()>(())
    });
    assert!(r.is_err());
    drop(s);
    assert!(std::fs::read(&p).unwrap() != bytes && journal_path(&p).exists());
    let mut app = App::default();
    app.open_path(&p);
    assert!(app.doc.is_some() && app.messages.is_empty() && app.error.is_none());
    assert!(std::fs::read(&p).unwrap() == bytes);
    assert!(!journal_path(&p).exists());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// STO-05 v1.1 §2.4.2 through the app's open path: a crashed file is
/// checked and logged and opens silently; its clean close writes `AC`
/// (T09); a read-only one is never written (T12); a damaged one is not
/// opened and gets FileMaker's alert (T11).
#[test]
fn crashed_file_opening() {
    let (dir, p, mut bytes) = shop_on_disk("crashed");
    bytes[0x800] = 0;
    std::fs::write(&p, &bytes).unwrap();
    let log = fmstore::recover::log_path(&p);
    let mut app = App::default();
    app.open_path(&p);
    assert!(app.doc.is_some() && app.messages.is_empty());
    assert!(
        std::fs::read_to_string(&log)
            .unwrap()
            .contains("Réinitialiser")
    );
    assert_eq!(
        std::fs::read(&p).unwrap(),
        bytes,
        "nothing written at opening"
    );
    drop(app);
    assert_eq!(std::fs::read(&p).unwrap()[0x800], 0xAC);

    // Read-only: opens, logged, unchanged after close.
    std::fs::write(&p, &bytes).unwrap();
    std::fs::remove_file(&log).unwrap();
    let mut perm = std::fs::metadata(&p).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&p, perm.clone()).unwrap();
    let mut app = App::default();
    app.open_path(&p);
    assert!(app.doc.is_some() && app.messages.is_empty());
    assert!(log.exists());
    drop(app);
    assert_eq!(
        std::fs::read(&p).unwrap(),
        bytes,
        "read-only: flag stays 00"
    );
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&p, perm).unwrap();

    // Damaged: a next link past the end of the file.
    bytes[2 * 4096 + 4..2 * 4096 + 8].copy_from_slice(&9999u32.to_be_bytes());
    std::fs::write(&p, &bytes).unwrap();
    let mut app = App::default();
    app.open_path(&p);
    assert!(app.doc.is_none());
    assert_eq!(
        app.messages,
        [(
            String::new(),
            "“Shop.fmp12” ne peut être ouvert car il est endommagé. Utilisez la commande Récupérer pour récupérer le fichier.".to_string()
        )]
    );
    drop(app);
    assert_eq!(std::fs::read(&p).unwrap(), bytes, "damaged: not written");
    assert!(
        std::fs::read_to_string(&log)
            .unwrap()
            .contains("ECHEC du contrôle de cohérence, erreur 805")
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// The close box of the embedded window titled `title`.
fn close_box(h: &mut Harness<'_, App>, title: &str) {
    let r = h
        .get_all_by_role(egui::accesskit::Role::Window)
        .find(|w| {
            w.accesskit_node()
                .label()
                .is_some_and(|l| l.contains(title))
        })
        .unwrap()
        .rect();
    let at = egui::pos2(r.right() - 14.0, r.top() + 14.0);
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
}

/// 🔸 Closing the Script Workspace with unsaved changes asks: Cancel
/// keeps it open, Don't Save drops the new script, Save keeps it, and it
/// is at once in Specify Script's list (the engine's scripts).
#[test]
fn closing_the_workspace_asks() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    let open_new_script = |h: &mut Harness<'_, App>| {
        h.state_mut().open_workspace();
        h.run_steps(3);
        h.get_by_label(tr("New Script")).click();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert!(h.state().workspace.dirty);
    };
    let engine_has = |h: &Harness<'_, App>| {
        let e = h.state().engine.as_ref().unwrap();
        e.scripts.iter().any(|s| s.name == tr("New Script"))
    };
    open_new_script(&mut h);
    close_box(&mut h, tr("Script Workspace"));
    assert!(h.state().workspace.open, "still open while asked");
    h.get_by_label(i18n::close_workspace_question());
    h.get_all_by_label(tr("Cancel")).last().unwrap().click();
    h.run_steps(2);
    assert!(h.state().workspace.open && h.state().workspace.dirty);
    close_box(&mut h, tr("Script Workspace"));
    h.get_by_label(tr("Don't Save")).click();
    h.run_steps(2);
    assert!(!h.state().workspace.open);
    assert!(!engine_has(&h));
    // Reopened, a new script again, saved this time.
    open_new_script(&mut h);
    close_box(&mut h, tr("Script Workspace"));
    h.get_all_by_label(tr("Save")).last().unwrap().click();
    h.run_steps(2);
    assert!(!h.state().workspace.open);
    assert!(engine_has(&h));
    assert!(h.state().dirty, "the new file now asks on close");
}

/// REC-02 §2.2 and REC-06 §2.1 in the app: typing into a global opens no
/// record (`Get ( RecordOpenState )` 0, G03), every record sees it and it
/// reaches the file; typing into `t` opens it (G17). A new record takes
/// its on-creation serial at once and its on-commit serial at the commit
/// (N02–N03), a duplicate keeps the copy until its commit (N07–N08).
#[test]
fn globals_and_serials_in_the_app() {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    let to = db.occurrences[0].id;
    let txt = FieldSpec::new("t", DataType::Text);
    let txt = db.add_field(&mut file, t, &txt).unwrap();
    let mut g = FieldSpec::new("gT", DataType::Text);
    g.storage.global = true;
    let gt = db.add_field(&mut file, t, &g).unwrap();
    let mut s = FieldSpec::new("sN", DataType::Number);
    s.auto_enter.serial = Some("1".into());
    let sn = db.add_field(&mut file, t, &s).unwrap();
    // `sC`: on commit, A7 by 2 (no Manage Database option for it yet).
    let mut bytes = file.bytes().to_vec();
    let mut spec = fmstore::fields::NewField::standard(fmstore::fields::DataType::Text);
    spec.options = fmstore::options::Options::PLAIN
        .with_serial_on_commit(true)
        .with_serial_increment(2);
    spec.side.next_serial = Some("A7".into());
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let (sc, _) =
        fmstore::fields::create_field(&mut bytes, t, "sC", &spec, who, Default::default()).unwrap();
    db.reload_schema(&mut file, bytes).unwrap();
    for _ in 0..2 {
        db.new_record(t).unwrap();
    }
    let file = fmp12::File::from_bytes(db.save(&file).unwrap()).unwrap();
    let mut layouts = fmp12::layouts::layouts(&file).unwrap();
    let lay = &mut layouts[0];
    let top = lay.parts.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    for (n, f) in [txt, gt].into_iter().enumerate() {
        let left = 10.0 + 130.0 * n as f64;
        lay.objects.push(fmp12::layouts::LayoutObject {
            id: 100 + n as u64,
            kind: 1,
            bounds: fmp12::layouts::Bounds {
                top,
                left,
                bottom: top + 22.0,
                right: left + 120.0,
            },
            field: Some((0x104000 | to as u64, f as u64, 1)),
            ..Default::default()
        });
    }
    let bytes = fmp12::save::save_layouts(&file, &layouts).unwrap();
    let mut app = App::default();
    app.open("fnd".into(), bytes);
    let mut h = harness_for(app);
    h.run_steps(3);
    let value = |h: &Harness<'_, App>, r: usize, f: u32| {
        h.state().doc.as_ref().unwrap().db.value(t, r, f).to_text()
    };
    retype(&mut h, 1, "alpha");
    h.run_steps(2);
    assert!(h.state().editing.is_none(), "G03: the record is not opened");
    assert_eq!(value(&h, 1, gt), "alpha");
    // REC-02 v1.2 J07: while the cursor is in it, relationships keep the
    // value from before the typing; exited (J08), the new one.
    let held = |h: &Harness<'_, App>| {
        let d = h.state().doc.as_ref().unwrap();
        d.db.table(t).unwrap().held_globals.get(&gt).cloned()
    };
    assert_eq!(held(&h).as_deref(), Some(""), "J07");
    let d = h.state().doc.as_ref().unwrap();
    let saved = saved_bytes(d, None).unwrap();
    let on_disk = fmstore::records::read_global(&saved, t, u16::try_from(gt).unwrap());
    assert_eq!(on_disk.unwrap().as_deref(), Some("alpha"));
    retype(&mut h, 0, "zz");
    h.run_steps(2);
    assert!(h.state().editing.is_some(), "G17: typing into t opens it");
    assert_eq!(held(&h), None, "J08: gT was exited");
    // N02–N03 (records 1 and 2 took 1 and 2).
    h.state_mut().new_record();
    h.run_steps(2);
    let both = |h: &Harness<'_, App>, r| (value(h, r, sn), value(h, r, sc));
    assert_eq!(both(&h, 2), ("3".into(), "".into()), "N02");
    assert!(h.state_mut().commit_record());
    assert_eq!(value(&h, 2, sc), "A7", "N03");
    // N07–N08: the copy holds A7 until its commit.
    h.state_mut().duplicate_record();
    h.run_steps(2);
    assert_eq!(both(&h, 3), ("4".into(), "A7".into()), "N07");
    assert!(h.state_mut().commit_record());
    assert_eq!(value(&h, 3, sc), "A9", "N08");
}

/// LAY-09 v1.4 §2.4: Insert › Page Number Symbol with nothing selected
/// makes a new text object holding `{{1015}}`; v1.11 §2.1.2: the
/// selection unchanged, the item still enabled.
#[test]
fn insert_page_symbol_makes_a_text_object() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    h.state_mut().enter_layout();
    h.run_steps(3);
    let label = if crate::i18n::french() {
        "Symbole du numéro de page"
    } else {
        "Page Number Symbol"
    };
    let before: Vec<u64> = designer(&h).layout.objects.iter().map(|o| o.id).collect();
    assert!(!designer(&h).has_selection());
    h.get_by_label(tr("Insert")).click();
    h.run_steps(2);
    h.get_by_label_contains(label).click();
    h.run_steps(2);
    let ds = designer(&h);
    let new: Vec<_> = ds
        .layout
        .objects
        .iter()
        .filter(|o| !before.contains(&o.id))
        .collect();
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].kind, fmp12::layouts::kind::TEXT);
    assert_eq!(new[0].text.as_deref(), Some("{{1015}}"));
    // v1.5 §2.5 (P01): with the placeholder bit, written as 7.1 = 8.
    assert_eq!(new[0].text_flags, Some(8));
    assert!(new[0].live_text());
    let d = h.state().doc.as_ref().unwrap();
    let mut layouts = d.db.layouts.clone();
    for l in layouts.iter_mut().filter(|l| l.id == ds.layout.id) {
        *l = ds.layout.clone();
    }
    let f = fmp12::File::from_bytes(fmp12::save::save_layouts(&d.file, &layouts).unwrap()).unwrap();
    let saved = fmp12::layouts::layouts(&f).unwrap();
    let flags = saved
        .iter()
        .flat_map(|l| &l.objects)
        .find(|o| o.text.as_deref() == Some("{{1015}}"))
        .and_then(|o| o.text_flags);
    assert_eq!(flags, Some(8));
    // LAY-09 v1.11 §2.1.2: the selection is not changed, and the item
    // stays enabled in every state.
    assert!(ds.selection().is_empty());
    h.get_by_label(tr("Insert")).click();
    h.run_steps(2);
    assert!(
        !h.get_by_label_contains(label)
            .accesskit_node()
            .is_disabled()
    );
}

/// PRN-02 v1.4 §2.1a: the Save Records as PDF step's stored source goes
/// through the print path: 1 the found set, 2 the current record, 3–6 one
/// blank record as formatted, with boxes, underlines, placeholder text.
#[test]
fn pdf_step_source_choices() {
    use crate::script_ui::{PrintChoice, PrintRecords};
    let c = PrintChoice::of_pdf_source;
    assert_eq!(c(0).records, PrintRecords::Found);
    assert_eq!(c(1).records, PrintRecords::Found);
    assert_eq!(c(2).records, PrintRecords::Current);
    for v in 3..=6 {
        assert_eq!(
            (c(v).records, c(v).blank_style),
            (PrintRecords::Blank, usize::from(v - 3))
        );
    }
    assert_eq!(c(7).records, PrintRecords::Found);
    let mut app = shop_app();
    let pages = |app: &mut App, v| {
        let b = app.pdf_bytes_as(None, &c(v)).unwrap();
        let n = |k: &[u8]| b.windows(k.len()).filter(|w| *w == k).count();
        n(b"/Type /Page") - n(b"/Type /Pages")
    };
    let b = app.pdf_bytes_as(None, &PrintChoice::default()).unwrap();
    let n = |k: &[u8]| b.windows(k.len()).filter(|w| *w == k).count();
    assert_eq!(pages(&mut app, 1), n(b"/Type /Page") - n(b"/Type /Pages"));
    assert_eq!(pages(&mut app, 2), 1);
    assert_eq!(pages(&mut app, 4), 1);
}

/// APP-01 v1.2 §2.3 (M09–M11): Find and Preview mode straight from Layout
/// mode, after the save question: *Annuler* stays with the change, *Non*
/// drops it, *Enregistrer* saves it. The layout and the record stay.
#[test]
fn leave_layout_for_find_or_preview() {
    let mut app = shop_app();
    let t = app.table().unwrap();
    let d = app.doc.as_mut().unwrap();
    d.db.new_record(t).unwrap();
    app.current.insert(t, 1);
    let layout = app.layout;
    let mut h = harness_for(app);
    h.run_steps(2);
    let dup = || fmp12::layouts::LayoutObject {
        id: 900,
        kind: fmp12::layouts::kind::TEXT,
        bounds: fmp12::layouts::Bounds {
            top: 300.0,
            left: 10.0,
            bottom: 320.0,
            right: 100.0,
        },
        text: Some("DUP".into()),
        ..Default::default()
    };
    let saved = |h: &Harness<'_, App>| {
        let d = h.state().doc.as_ref().unwrap();
        d.layouts[layout]
            .objects
            .iter()
            .any(|o| o.text.as_deref() == Some("DUP"))
    };
    h.state_mut().enter_layout();
    h.state_mut()
        .designer
        .as_mut()
        .unwrap()
        .paste_objects(vec![dup()], 0.0);
    h.run_steps(2);
    // M10: Cancel keeps Layout mode and the change.
    menu5(&mut h, "View", "Browse Mode");
    h.get_by_label(tr("Cancel")).click();
    h.run_steps(3);
    assert_eq!(h.state().mode(), Mode::Layout);
    assert!(h.state().designer.as_ref().unwrap().changed());
    // M09: Preview Mode (Ctrl+U), No: page 1, the change dropped.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::U);
    h.run_steps(3);
    h.get_by_label(tr("No")).click();
    h.run_steps(3);
    assert_eq!(h.state().mode(), Mode::Preview);
    assert_eq!((h.state().page, h.state().layout), (0, layout));
    assert_eq!(h.state().current[&t], 1);
    assert!(!saved(&h));
    // M11: Find Mode from the menu, Save: one request, the change saved.
    h.state_mut().browse_mode();
    h.state_mut().enter_layout();
    h.state_mut()
        .designer
        .as_mut()
        .unwrap()
        .paste_objects(vec![dup()], 0.0);
    h.run_steps(2);
    menu5(&mut h, "View", "Find Mode");
    h.get_by_label(tr("Save")).click();
    h.run_steps(3);
    assert_eq!(h.state().mode(), Mode::Find);
    assert_eq!((h.state().requests.len(), h.state().layout), (1, layout));
    assert!(saved(&h));
    // Back in Browse mode, the record current before Layout mode.
    h.state_mut().browse_mode();
    assert_eq!(h.state().current[&t], 1);
}

/// SCR-25 v1.1 §2.9: Open Manage Database pauses the script and, after
/// Annuler, it goes on with error 0; Open Manage Layouts does not pause.
/// SCR-05 v1.1 §2.1: Perform Script of a missing script shows « Ce script
/// n'existe pas… » [OK], then the « Continuer » question; Continuer goes on.
#[test]
fn manage_steps_pause_and_error_104_alerts() {
    let fr = i18n::french();
    let l = |a: &'static str, b: &'static str| if fr { a } else { b };
    let mut app = App::default();
    app.open_more("s".into(), fmp12::schema_edit::new_file("s").unwrap());
    let mut h = harness_for(app);
    h.run_steps(2);
    add_script(
        &mut h,
        900,
        "DM",
        &[
            (38, "", ""),
            (id::SET_VARIABLE, "$$db", "Get ( LastError )"),
            (151, "", ""),
            (id::SET_VARIABLE, "$$lay", "Get ( LastError )"),
            (id::PERFORM_SCRIPT, "", ""),
            (id::SET_VARIABLE, "$$after", "Get ( LastError )"),
        ],
    );
    h.state_mut()
        .start_run(false, |e, host| e.start(host, 900, None));
    h.run_steps(3);
    assert!(h.state().manage_db.is_some());
    assert_eq!(global(&h, "$$db"), None, "paused on the dialog");
    h.get_all_by_label(l("Annuler", "Cancel"))
        .last()
        .unwrap()
        .click();
    h.run_steps(4);
    assert_eq!(global(&h, "$$db").as_deref(), Some("0"));
    assert_eq!(global(&h, "$$lay").as_deref(), Some("0"), "no pause");
    h.get_by_label(l(
        "Ce script n'existe pas ou a été supprimé.",
        "This script does not exist or has been deleted.",
    ));
    h.get_all_by_label("OK").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(global(&h, "$$after"), None);
    h.get_by_label_contains(l("Continuer l'exécution", "Continue running"));
    h.get_all_by_label(l("Continuer", "Continue"))
        .last()
        .unwrap()
        .click();
    h.run_steps(3);
    assert_eq!(global(&h, "$$after").as_deref(), Some("104"));
    assert!(h.state().active.is_none());
    assert!(script_ui::error_alerts(503).is_empty(), "503: no alert");
    let a = script_ui::error_alerts(201);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].buttons, ["OK"]);
}

/// Two occurrences of one table keep their own found sets through a
/// script's dialog, and after the script the app shows the set found last,
/// not the one of the occurrence with the highest id.
#[test]
fn found_sets_of_two_occurrences() {
    for suspend in [true, false] {
        let mut app = shop_app();
        let d = app.doc.as_mut().unwrap();
        let ct = d.db.tables.iter().find(|t| t.name == "Clients").unwrap().id;
        let on = |n: &str| d.layouts.iter().position(|l| l.name == n).unwrap();
        let (clients, invoices) = (on("Clients"), on("Invoices"));
        // Clients 2: a higher occurrence of the same table.
        let mut o =
            d.db.occurrences
                .iter()
                .find(|o| o.name == "Clients")
                .unwrap()
                .clone();
        o.id = d.db.occurrences.iter().map(|o| o.id).max().unwrap() + 1;
        o.name = "Clients 2".into();
        let mut l = d.layouts[clients].clone();
        l.id = 77;
        l.name = "Clients 2".into();
        l.table_occurrence = 0x104000 | u64::from(o.id);
        d.db.occurrences.push(o);
        d.db.layouts.push(l.clone());
        d.layouts.push(l);
        let ids = [clients, invoices].map(|l| d.layouts[l].id);
        app.layout = invoices;
        app.found.insert(ct, vec![0, 1]);
        let go = |l: u32| {
            let mut s = Step::new(id::GO_TO_LAYOUT);
            s.params = StepParams::GoToLayout {
                dest: fmp12::scripts::LayoutDest::Layout(l),
                animation: Default::default(),
            };
            s
        };
        let mut h = harness_for(app);
        h.run_steps(3);
        let dialog = (id::SHOW_CUSTOM_DIALOG, "\"T\"", "\"M\"");
        let count = |n: &'static str| (id::SET_VARIABLE, n, "Get ( FoundCount )");
        add_script(
            &mut h,
            962,
            "Two",
            &[dialog, count("$$one"), dialog, count("$$two")],
        );
        let scripts = &mut h.state_mut().engine.as_mut().unwrap().scripts;
        let s = &mut scripts.iter_mut().find(|s| s.id == 962).unwrap().steps;
        let [d1, one, d2, two] = <[Step; 4]>::try_from(std::mem::take(s)).unwrap();
        let mut omit = Step::new(id::OMIT_RECORD);
        omit.params = StepParams::None;
        *s = vec![go(ids[0]), omit, go(ids[1])];
        if suspend {
            s.push(d1);
        }
        // Back on Clients, then on Clients 2 and back, its set apart.
        s.extend([go(ids[0]), one, go(77)]);
        if suspend {
            s.push(d2);
        }
        s.extend([go(ids[0]), two, go(ids[1])]);
        h.state_mut().pending_script = Some(962);
        h.run_steps(4);
        for _ in 0..2 * usize::from(suspend) {
            h.get_all_by_label("OK").last().unwrap().click();
            h.run_steps(4);
        }
        assert!(h.state().active.is_none());
        let g = |n: &str| global(&h, n);
        assert_eq!(
            (g("$$one"), g("$$two")),
            (Some("1".into()), Some("1".into()))
        );
        assert_eq!(h.state().found[&ct], [1]);
        // Clients 2 still has both for the next script.
        let w = h.state_mut().whole_window().unwrap();
        let mut sizes: Vec<usize> = w.saved.values().map(|s| s.found.len()).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 2]);
    }
}

/// A record a script left open, then edited and committed in the app: a
/// later script's Revert Record, there or on another record, keeps it.
#[test]
fn a_commit_in_the_app_closes_what_scripts_left_open() {
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    let clients = d.layouts.iter().position(|l| l.name == "Clients").unwrap();
    let to = (d.layouts[clients].table_occurrence & 0xFFF) as u32;
    let t = d.db.table_of(to).unwrap();
    let (ct, name) = (t.id, t.field_by_name("Name").unwrap().id);
    app.layout = clients;
    let mut h = harness_for(app);
    h.run_steps(3);
    let mut set = Step::new(id::SET_FIELD);
    set.params = StepParams::SetField {
        field: Some(fmp12::scripts::FieldRef {
            to,
            field: name,
            repetition: 1,
        }),
        value: Some({
            let d = h.state().doc.as_ref().unwrap();
            let names = script::text::Names {
                db: &d.db,
                scripts: &[],
            };
            names.compile("\"Script\"").unwrap()
        }),
        repetition: None,
    };
    let revert = Step::new(id::REVERT_RECORD);
    let app = h.state_mut();
    let e = app.engine.as_mut().unwrap();
    for (i, steps) in [(963, vec![set.clone()]), (964, vec![set, revert])] {
        e.scripts.push(fmp12::scripts::Script {
            id: i,
            name: format!("S{i}"),
            options: 0,
            steps,
        });
    }
    for next in [0, 1] {
        app.current.insert(ct, 0);
        app.start_run(false, |e, h| e.start(h, 963, None));
        // The user types over it and leaves the record.
        let db = &mut app.doc.as_mut().unwrap().db;
        db.set_values(ct, 0, &[(name, "User".into())]);
        app.editing = Some((ct, 0));
        assert!(app.commit_record());
        app.current.insert(ct, next);
        app.start_run(false, |e, h| e.start(h, 964, None));
        let db = &app.doc.as_ref().unwrap().db;
        let v = [0, 1].map(|r| db.value(ct, r, name).to_text());
        assert_eq!(v, ["User", "Bob"], "then on record {next}");
    }
}

/// SCR-11 §2.1 through the app: a script that goes to another table's
/// layout and back leaves the record the user was on; a record deleted in
/// one window (Records › Delete Record, confirmed) leaves the found set
/// and the current record of the window behind right.
#[test]
fn found_sets_across_layouts_and_windows() {
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    let on = |n: &str| d.layouts.iter().position(|l| l.name == n).unwrap();
    let (clients, invoices) = (on("Clients"), on("Invoices"));
    let ids = [clients, invoices].map(|l| d.layouts[l].id);
    let ct = d.db.tables.iter().find(|t| t.name == "Clients").unwrap().id;
    d.db.new_record(ct).unwrap();
    app.layout = clients;
    app.found.insert(ct, vec![1, 2]);
    app.current.insert(ct, 1);
    let go = |l: u32| {
        let mut s = Step::new(id::GO_TO_LAYOUT);
        s.params = StepParams::GoToLayout {
            dest: fmp12::scripts::LayoutDest::Layout(l),
            animation: Default::default(),
        };
        s
    };
    let mut h = harness_for(app);
    h.run_steps(3);
    let app = h.state_mut();
    let scripts = &mut app.engine.as_mut().unwrap().scripts;
    scripts.push(fmp12::scripts::Script {
        id: 961,
        name: "There and back".into(),
        options: 0,
        steps: vec![go(ids[1]), go(ids[0])],
    });
    app.pending_script = Some(961);
    h.run_steps(4);
    let app = h.state_mut();
    assert_eq!(app.layout, clients);
    assert_eq!((&app.found[&ct], app.current[&ct]), (&vec![1, 2], 1));
    // A second window on the same records deletes Bob.
    let first = app.front_name();
    app.new_window();
    app.current.insert(ct, 0);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    h.get_by_label("Delete").click();
    h.run_steps(3);
    let app = h.state_mut();
    assert_eq!(app.found[&ct], [1]);
    app.select_window(&first);
    // Of Ada and the new record, the latter is found, and current.
    assert_eq!((&app.found[&ct], app.current[&ct]), (&vec![1], 0));
}

/// Makes `app`'s open file one of an account with a copy of [Read-Only
/// Access] changed by `change`.
pub(crate) fn restrict(app: &mut App, change: impl FnOnce(&mut fmp12::security::PrivilegeSet)) {
    use fmp12::security::{Account, Security};
    let blank = include_bytes!("../../fmp12/assets/blank.fmp12").to_vec();
    let mut sec = Security::load(&fmp12::File::from_bytes(blank).unwrap()).unwrap();
    let mut set = sec.sets[2].clone();
    change(&mut set);
    let id = sec.add_set(set);
    sec.add_account(Account::new("v", "test123", id));
    app.doc.as_mut().unwrap().db.access = engine::Access {
        session: Some(sec.login("v", "test123").unwrap()),
        ..Default::default()
    };
}

/// SEC-02 §2.1, §2.2: an account that only views layouts and only runs
/// scripts reaches neither Layout mode nor the Script Workspace, nor
/// (IO-07 §2) the XML copy: the menu commands are off, and each action is
/// refused with the privilege alert.
#[test]
fn layout_mode_and_workspace_need_modifiable() {
    let (mut app, ..) = dates_app();
    assert!(app.may_edit_layout(app.layout) && app.may_edit_scripts());
    restrict(&mut app, |_| {});
    let mut h = harness_for(app);
    h.run_steps(2);
    for f in [
        (|a: &mut App| a.enter_layout()) as fn(&mut App),
        |a| a.open_workspace(),
        |a| a.save_xml(),
    ] {
        f(h.state_mut());
        h.run_steps(3);
        assert!(h.state().mode() == Mode::Browse && !h.state().workspace.open);
        h.get_by_label(security_ui::denied());
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(h.query_by_label(security_ui::denied()).is_none());
    }
}

/// SEC-02 §2.5: Browse, Preview and Table view draw `<No Access>`, not the
/// value of a field the account cannot see.
#[test]
fn unseen_values_are_drawn_nowhere() {
    use fmp12::security::{NO_ACCESS, RecordAccess, TableAccess};
    let (mut app, t, [_, ts, _]) = dates_app();
    restrict(&mut app, |s| {
        let mut a = TableAccess {
            access: RecordAccess::ALL,
            ..Default::default()
        };
        a.fields.insert(ts, NO_ACCESS);
        s.tables.insert(t, a);
    });
    let mut h = harness_for(app);
    let check = |h: &Harness<'_, App>, what: &str| {
        let shown = crate::lay02_tests::painted(h);
        let has = |s: &str| shown.iter().any(|x| x.contains(s));
        assert!(
            !has("10:00") && has(tr(engine::NO_ACCESS_TEXT)),
            "{what}: {shown:?}"
        );
    };
    for view in [View::Form, View::List, View::Table] {
        h.state_mut().set_view(view);
        h.run_steps(3);
        check(&h, &format!("{view:?}"));
    }
    h.state_mut().set_view(View::Form);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    assert!(h.state().mode() == Mode::Preview);
    check(&h, "Preview");
}

/// « Enregistrements via ce modèle » (Claris help, « Editing layouts
/// privileges »): with no access the layout draws `<No Access>` in every
/// field and no find on it tells a value; view only, it shows them but no
/// record is made, changed or deleted through it.
#[test]
fn records_through_a_layout_need_its_privilege() {
    use fmp12::security::{LAYOUTS, NO_ACCESS, RecordAccess, TableAccess, VIEW_ONLY};
    for through in [NO_ACCESS, VIEW_ONLY] {
        let (mut app, t, [d, ..]) = dates_app();
        let id = app.doc.as_ref().unwrap().layouts[app.layout].id;
        restrict(&mut app, |s| {
            let a = TableAccess {
                access: RecordAccess::ALL,
                ..Default::default()
            };
            s.tables.insert(t, a);
            s.set_item(LAYOUTS, Some(id), VIEW_ONLY, through);
        });
        let mut h = harness_for(app);
        let seen = through == VIEW_ONLY;
        for view in [View::Form, View::List, View::Table] {
            h.state_mut().set_view(view);
            h.run_steps(3);
            let shown = crate::lay02_tests::painted(&h);
            let has = |s: &str| shown.iter().any(|x| x.contains(s));
            assert_eq!(
                (has("10:00"), has(tr(engine::NO_ACCESS_TEXT))),
                (seen, !seen),
                "{view:?}: {shown:?}"
            );
        }
        let db = |h: &Harness<'_, App>| h.state().doc.as_ref().unwrap().db.clone();
        let find = engine::Request {
            criteria: vec![(d, "*".into())],
            omit: false,
        };
        assert_eq!(engine::find(&db(&h), t, &[find]).is_ok(), seen);
        // Calculations and scripts are not the layout's.
        assert!(!db(&h).value(t, 0, d).is_empty());
        h.state_mut().new_record();
        h.state_mut().duplicate_record();
        h.state_mut().delete_records(&[0]);
        h.run_steps(3);
        assert_eq!(db(&h).table(t).unwrap().records.len(), 1);
        assert!(!db(&h).can_edit_field(t, 0, d));
    }
}

/// What drawing keeps ([`crate::memo`]) for one account is not shown to the
/// next, nor what a full-access script's step made to the account.
#[test]
fn kept_values_are_the_accounts_own() {
    use fmp12::security::{NO_ACCESS, RecordAccess, TableAccess, VALUE_LISTS};
    let (mut app, t, [_, ts, _]) = dates_app();
    let list = fmp12::valuelists::ValueList {
        id: 77,
        name: "L".into(),
        source: fmp12::valuelists::Source::Custom("a\rb".into()),
        raw: Vec::new(),
    };
    app.doc.as_mut().unwrap().db.value_lists.push(list);
    let items = |app: &App| app.doc.as_ref().unwrap().list_items(77).0.len();
    let mut h = harness_for(app);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    let painted = |h: &Harness<'_, App>| {
        let shown = crate::lay02_tests::painted(h);
        shown.iter().any(|x| x.contains("10:00"))
    };
    assert!(painted(&h));
    assert_eq!(items(h.state()), 2);
    restrict(h.state_mut(), |s| {
        s.set_item(VALUE_LISTS, Some(77), NO_ACCESS, 0);
        let mut a = TableAccess {
            access: RecordAccess::ALL,
            ..Default::default()
        };
        a.fields.insert(ts, NO_ACCESS);
        s.tables.insert(t, a);
    });
    h.run_steps(3);
    assert!(!painted(&h));
    assert_eq!(items(h.state()), 0);
    assert_eq!(h.state_mut().elevated(true, |a| items(a)), 2);
    assert_eq!(items(h.state()), 0);
}

/// SEC-02 §2.1: a read-only account types into a global field, and the
/// value stays when the field is left; an ordinary field takes nothing.
#[test]
fn read_only_account_types_into_a_global() {
    let (mut app, t, [d, ts, _]) = dates_app();
    let db = &mut app.doc.as_mut().unwrap().db;
    let tbl = db.tables.iter_mut().find(|x| x.id == t).unwrap();
    let f = tbl.fields.iter_mut().find(|f| f.id == d).unwrap();
    let global = f.def.store_options().with_global(true);
    f.def.options.splice(2.., global.bytes().iter().copied());
    restrict(&mut app, |_| {});
    calc::functions::set_use_system_formats(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    click_input(&mut h, 0);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("3/4/2005".into()));
    h.run_steps(2);
    // Left by a click beside it: the global is the only edit box, Tab
    // would come back to it.
    let at = egui::pos2(700.0, 600.0);
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    assert!(h.query_by_label(security_ui::denied()).is_none());
    let stored = |h: &Harness<'_, App>, f| {
        let db = &h.state().doc.as_ref().unwrap().db;
        db.stored_rep(t, 0, f, 1).unwrap_or_default().to_string()
    };
    assert_eq!(stored(&h, d), "3/4/2005");
    assert_eq!(stored(&h, ts), "1/31/2024 10:00 AM");
    calc::functions::set_use_system_formats(true);
}

/// FileMaker 26: typing what ends a limited edit right goes on, and is
/// kept when the field is left; after the commit the record is closed.
#[test]
fn typing_keeps_the_edit_right_until_the_commit() {
    use fmp12::security::{
        LAYOUTS, Level, MODIFIABLE, RecordAccess, TableAccess, VIEW_ONLY, limit,
    };
    let (mut app, t, [_, ts, _]) = dates_app();
    let at = app.layout;
    // Without a format the boxes are edit boxes before a click too.
    for o in &mut app.doc.as_mut().unwrap().layouts[at].objects {
        o.format = None;
    }
    let db = &app.doc.as_ref().unwrap().db;
    let names = fmp12::calc::FileNames {
        tables: db.tables.iter().map(engine::Table::schema).collect(),
        occurrences: db.occurrences.clone(),
        custom_functions: Vec::new(),
    };
    let name = db.table(t).unwrap().name.clone();
    let src = format!("Year ( {name}::TS ) > 2000");
    let mut a = TableAccess {
        access: RecordAccess {
            edit: Level::Limited,
            ..RecordAccess::ALL
        },
        ..Default::default()
    };
    a.limits[engine::Action::Edit as usize] = Some(limit(&src, t, &names).unwrap());
    restrict(&mut app, |s| {
        s.set_item(LAYOUTS, None, VIEW_ONLY, MODIFIABLE);
        s.tables.insert(t, a);
    });
    calc::functions::set_use_system_formats(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    let may = |h: &Harness<'_, App>| {
        let db = &h.state().doc.as_ref().unwrap().db;
        db.can_edit_field(t, 0, ts)
    };
    assert!(may(&h));
    click_input(&mut h, 1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("1".into()));
    h.run_steps(3);
    assert!(may(&h), "still typing");
    h.event(egui::Event::Text("/1".into()));
    h.run_steps(3);
    let raw = |h: &Harness<'_, App>| {
        let db = &h.state().doc.as_ref().unwrap().db;
        db.table(t).unwrap().raw(0, ts).cloned().unwrap_or_default()
    };
    assert_eq!(raw(&h), "1/1");
    h.state_mut().revert_record();
    h.run_steps(2);
    assert!(may(&h) && raw(&h).len() > 5, "{}", raw(&h));
    let db = &h.state().doc.as_ref().unwrap().db;
    assert!(db.access.open.is_empty());
    calc::functions::set_use_system_formats(true);
}

/// CAL-30 §2.3: the files a full-access script saves hold every value;
/// the account's own script, and its own export, leave out those it cannot
/// see.
#[test]
fn full_access_script_saves_every_value() {
    use fmp12::security::{NO_ACCESS, RecordAccess, TableAccess, flag};
    let dir = std::env::temp_dir().join(format!("bc_full_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for full in [false, true] {
        let (mut app, t, [_, ts, tm]) = dates_app();
        app.doc.as_mut().unwrap().path = Some(dir.join("d.fmp12"));
        restrict(&mut app, |s| {
            s.set_flag(flag::EXPORT, true);
            let mut a = TableAccess {
                access: RecordAccess::ALL,
                ..Default::default()
            };
            a.fields.insert(ts, NO_ACCESS);
            s.tables.insert(t, a);
        });
        let mut h = harness_for(app);
        h.run_steps(2);
        add_script(&mut h, 900, "X", &[(143, "", "")]);
        let e = h.state_mut().engine.as_mut().unwrap();
        let s = &mut e.scripts.last_mut().unwrap().steps[0];
        // No dialog; the path as FileMaker writes it (strings XOR 0x5A).
        s.options = 0x80;
        let x = |s: &[u8]| s.iter().map(|b| b ^ 0x5A).collect::<Vec<u8>>();
        let path = [
            &[0u8, 0, 0, 1, 4][..],
            &x(b"file"),
            &[0, 8],
            &x(b"out.xlsx"),
        ];
        s.raw_params.kv.insert((vec![128], 130), path.concat());
        if full {
            e.full_access.insert(900);
        }
        h.state_mut()
            .start_run(false, |e, host| e.start(host, 900, None));
        h.run_steps(4);
        assert!(h.state().active.is_none());
        let out = dir.join("out.xlsx");
        let bytes = std::fs::read(&out).expect("saved");
        std::fs::remove_file(&out).unwrap();
        let rows = engine::import::read_rows(engine::export::Format::Xlsx, &bytes).unwrap();
        let col = |n: &str| rows[0].iter().position(|c| c == n);
        let at = |c: Option<usize>| c.and_then(|c| rows[1].get(c)).cloned().unwrap_or_default();
        assert!(!at(col("T")).is_empty(), "{tm}: {rows:?}");
        assert_eq!(!at(col("TS")).is_empty(), full, "{rows:?}");
        // Its column stays, without its name.
        assert_eq!(col(tr(engine::NO_ACCESS_TEXT)).is_none(), full, "{rows:?}");
        // The rights go with the step.
        assert!(!h.state().doc.as_ref().unwrap().db.full_access());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Report assistant for an account that may modify the layouts: the
/// layout is made; with a script, only when it may modify scripts too, and
/// otherwise nothing is.
#[test]
fn report_with_a_script_needs_script_access() {
    use fmp12::security::{LAYOUTS, MODIFIABLE, SCRIPTS};
    for (scripts, named, made) in [
        (false, false, true),
        (false, true, false),
        (true, true, true),
    ] {
        let (mut app, _, [d, ..]) = dates_app();
        restrict(&mut app, |s| {
            s.set_item(LAYOUTS, None, MODIFIABLE, MODIFIABLE);
            if scripts {
                s.set_item(SCRIPTS, None, MODIFIABLE, 0);
            }
        });
        let doc = app.doc.as_ref().unwrap();
        let to = (doc.layouts[app.layout].table_occurrence & 0xFFF) as u32;
        let (n, had) = (
            doc.layouts.len(),
            app.engine.as_ref().unwrap().scripts.len(),
        );
        app.finish_layout(design::Then::Op(design::LayoutOp::Report {
            name: "R".into(),
            def: design::report::ReportDef {
                to,
                fields: vec![d],
                categories: Vec::new(),
                sort: Vec::new(),
                header: [0; 3],
                script: named.then(|| "Print R".to_string()),
            },
        }));
        assert_eq!(app.error, None);
        assert_eq!(app.messages.is_empty(), made);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.layouts.len(), n + usize::from(made));
        let now = app.engine.as_ref().unwrap().scripts.len();
        assert_eq!(now, had + usize::from(made && named));
        assert_eq!(app.dirty, made);
        assert!(!doc.db.full_access());
    }
}
