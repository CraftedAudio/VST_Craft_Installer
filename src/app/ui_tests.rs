//! Headless coverage for the installer as it presents the upstream interface.

use eframe::egui::{self, Key, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use vn_installer_ui::{InstallerUi, Intent, ThemeChoice};

use super::*;

#[test]
fn initial_zoom_only_shrinks_what_does_not_fit() {
    assert_eq!(fit_zoom(Vec2::ZERO), 1.0);
    assert_eq!(fit_zoom(Vec2::new(1400.0, 860.0)), 1.0);
    assert!((fit_zoom(Vec2::new(1920.0, 1040.0)) - 1040.0 / 860.0).abs() < 0.0001);
    let fit = fit_zoom(Vec2::new(1280.0, 680.0));
    assert!((fit - 680.0 / 860.0).abs() < 0.0001);
    assert!((680.0 / fit - 860.0).abs() < 0.001);
    assert_eq!(fit_zoom(Vec2::new(300.0, 300.0)), 0.78);
    assert_eq!(fit_zoom(Vec2::new(7680.0, 4320.0)), 2.0);
}

fn test_app() -> InstallerApp {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config = Config {
        plugins_repo: "test/plugins".into(),
        installer_repo: "test/installer".into(),
        token: None,
        manifest_file: Some(root.join("tests/fixtures/manifest.json")),
    };
    let client = Client::new(None);
    let catalog = Catalog::load(&client, &config).expect("fixture catalog loads");
    let (tx, rx) = channel();
    let standard = InstallDirs {
        vst3: root.join("review-no-such-vst3"),
        clap: root.join("review-no-such-clap"),
        guides: root.join("review-no-such-guides"),
    };
    let mut app = InstallerApp {
        config,
        client,
        standard_dirs: Ok(standard),
        state_dir: Err("test: no settings file".into()),
        preferences_dir: Err("test: no preferences file".into()),
        settings: Settings::default(),
        settings_error: None,
        copied: None,
        tx,
        rx,
        catalog: Some(catalog),
        loading: false,
        load_error: None,
        installed: InstalledState::default(),
        state_error: None,
        daws: Vec::new(),
        self_update: None,
        self_update_error: None,
        scan: ScanResult::default(),
        fit_window_zoom: false,
        zoom_maximized: None,
        scan_generation: 0,
        scanning: false,
        job: None,
        install_confirm: None,
        confirm: None,
        remove: None,
        setup: None,
        log: Vec::new(),
        emblems: HashMap::new(),
        app_icon: None,
        crafted_audio: [None, None],
        previews: PreviewCache::new(),
        ui: InstallerUi::new(),
    };
    app.sync_ui_selection();
    app
}

/// Apply the few requests these presentation tests need. The full handler is exercised by
/// the installer's operation tests and its real frame loop.
fn apply_test_intents(app: &mut InstallerApp, ctx: &egui::Context, intents: Vec<Intent>) {
    for intent in intents {
        match intent {
            Intent::SetTheme(choice) => {
                let mode = match choice {
                    ThemeChoice::Light => ThemeMode::Light,
                    ThemeChoice::Dark => ThemeMode::Dark,
                };
                app.set_theme(ctx, mode);
            }
            Intent::DismissSettingsError => app.settings_error = None,
            Intent::RequestInstall { suites } if !suites.is_empty() => {
                app.install_confirm = Some(Action::Install(suites));
                ctx.request_repaint();
            }
            Intent::ConfirmInstall | Intent::CancelInstall => {
                app.install_confirm = None;
                ctx.request_repaint();
            }
            Intent::PreviewRequested { name } => {
                app.previews.request(ctx, &name);
                ctx.request_repaint();
            }
            _ => {}
        }
    }
}

fn harness(app: InstallerApp) -> Harness<'static, InstallerApp> {
    Harness::builder()
        .with_size(Vec2::new(1400.0, 860.0))
        .with_max_steps(256)
        .with_context_setup(|ctx| {
            InstallerUi::configure(ctx);
            ctx.set_theme(egui::ThemePreference::Dark);
        })
        .build_ui_state(
            |ui, app| {
                app.previews.poll(ui.ctx());
                let view = app.installer_view(ui.ctx());
                let mut intents = Vec::new();
                app.ui.show(ui, &view, &mut intents);
                apply_test_intents(app, ui.ctx(), intents);
            },
            app,
        )
}

#[test]
fn a_settings_error_can_be_dismissed() {
    let mut app = test_app();
    app.settings_error = Some(
        "Could not save the theme: Could not write settings.json.tmp: Access is denied. \
         (os error 5)"
            .to_owned(),
    );
    let mut harness = harness(app);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::Button, "Dismiss error")
            .is_some()
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Dismiss error")
        .click();
    harness.run();
    assert!(harness.state().settings_error.is_none());
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::Button, "Dismiss error")
            .is_none()
    );
}

#[test]
fn suite_and_plugin_selection_update_the_browser() {
    let mut harness = harness(test_app());
    harness.run();
    assert_eq!(harness.state().ui.selected_suite_id(), Some("breakers"));
    assert_eq!(
        harness.state().ui.selected_plugin_name("breakers"),
        Some("C-FET 76")
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Nucleon Audio")
        .click();
    harness.run();
    assert_eq!(harness.state().ui.selected_suite_id(), Some("nucleon"));
    assert_eq!(
        harness.state().ui.selected_plugin_name("nucleon"),
        Some("Exosphere")
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Shellac")
        .click();
    harness.run();
    assert_eq!(
        harness.state().ui.selected_plugin_name("nucleon"),
        Some("Shellac")
    );
}

#[test]
fn search_filters_the_list_auto_selects_and_has_an_empty_state() {
    let mut harness = harness(test_app());
    harness.run();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.run();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("reverb");
    harness.run();
    assert_eq!(harness.state().ui.plugin_query(), "reverb");
    let view = harness.state().catalog_view().unwrap();
    let suite = view
        .suites
        .iter()
        .find(|suite| suite.id == "breakers")
        .unwrap();
    let visible = harness.state().ui.visible_plugin_names(suite);
    assert!(!visible.is_empty());
    assert!(visible.len() < 37);
    assert_eq!(
        harness.state().ui.selected_plugin_name("breakers"),
        visible.first().copied()
    );

    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().ui.plugin_query().is_empty());
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.run();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("zzzz");
    harness.run();
    let view = harness.state().catalog_view().unwrap();
    let suite = view
        .suites
        .iter()
        .find(|suite| suite.id == "breakers")
        .unwrap();
    assert!(harness.state().ui.visible_plugin_names(suite).is_empty());
}

#[test]
fn arrow_keys_move_through_the_visible_plugins() {
    let mut harness = harness(test_app());
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "C-Bus 4000G")
        .click();
    harness.run();
    assert_eq!(
        harness.state().ui.selected_plugin_name("breakers"),
        Some("C-Bus 4000G")
    );
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(
        harness.state().ui.selected_plugin_name("breakers"),
        Some("C-FET 76")
    );
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(
        harness.state().ui.selected_plugin_name("breakers"),
        Some("C-Bus 4000G")
    );
}

#[test]
fn install_folders_can_be_disclosed_and_collapsed() {
    let mut harness = harness(test_app());
    harness.run();
    assert!(!harness.state().ui.folders_open());
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Install folders")
        .click();
    harness.run();
    assert!(harness.state().ui.folders_open());
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Install folders")
        .click();
    harness.run();
    assert!(!harness.state().ui.folders_open());
}

#[test]
fn install_actions_open_a_confirmation_before_starting_any_job() {
    let mut harness = harness(test_app());
    harness.run();
    assert!(harness.state().job.is_none());

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Install all new")
        .click();
    harness.run();
    assert!(matches!(
        &harness.state().install_confirm,
        Some(Action::Install(ids)) if ids.len() == 6 && ids.iter().any(|id| id == "breakers")
    ));
    assert!(harness.state().job.is_none());
    assert!(harness.state().confirm.is_none());
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::Button, "Install 6 suites")
            .is_some()
    );

    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().install_confirm.is_none());
    assert!(harness.state().job.is_none());

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Install suite")
        .click();
    harness.run();
    assert!(matches!(
        &harness.state().install_confirm,
        Some(Action::Install(ids)) if ids == &vec!["breakers".to_owned()]
    ));
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::Button, "Install Breakers Audio")
            .is_some()
    );
    assert!(harness.state().job.is_none());

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Cancel")
        .click();
    harness.run();
    assert!(harness.state().install_confirm.is_none());
    assert!(harness.state().job.is_none());
}

#[test]
fn theme_and_install_controls_emit_requests_and_save_the_theme() {
    struct ActionState {
        app: InstallerApp,
        intents: Vec<Intent>,
    }

    let preferences = tempfile::tempdir().unwrap();
    let mut app = test_app();
    app.preferences_dir = Ok(preferences.path().to_path_buf());
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1400.0, 860.0))
        .with_max_steps(256)
        .with_context_setup(|ctx| {
            InstallerUi::configure(ctx);
            ctx.set_theme(egui::ThemePreference::Dark);
        })
        .build_ui_state(
            |ui, state| {
                state.app.previews.poll(ui.ctx());
                let view = state.app.installer_view(ui.ctx());
                let mut intents = Vec::new();
                state.app.ui.show(ui, &view, &mut intents);
                for intent in &intents {
                    match intent {
                        Intent::SetTheme(choice) => {
                            let mode = match choice {
                                ThemeChoice::Light => ThemeMode::Light,
                                ThemeChoice::Dark => ThemeMode::Dark,
                            };
                            state.app.set_theme(ui.ctx(), mode);
                        }
                        Intent::RequestInstall { suites } if !suites.is_empty() => {
                            state.app.install_confirm = Some(Action::Install(suites.clone()));
                            ui.ctx().request_repaint();
                        }
                        Intent::ConfirmInstall | Intent::CancelInstall => {
                            state.app.install_confirm = None;
                            ui.ctx().request_repaint();
                        }
                        Intent::PreviewRequested { name } => {
                            state.app.previews.request(ui.ctx(), name);
                            ui.ctx().request_repaint();
                        }
                        _ => {}
                    }
                }
                state.intents.extend(intents);
            },
            ActionState {
                app,
                intents: Vec::new(),
            },
        );
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Install all new")
        .click();
    harness.run();
    assert!(harness.state().intents.iter().any(|intent| {
        matches!(
            intent,
            Intent::RequestInstall { suites }
                if suites.len() == 6 && suites.iter().any(|id| id == "breakers")
        )
    }));
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Install 6 suites")
        .click();
    harness.run();
    assert!(
        harness
            .state()
            .intents
            .iter()
            .any(|intent| matches!(intent, Intent::ConfirmInstall))
    );
    assert!(harness.state().app.install_confirm.is_none());

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Switch to light theme")
        .click();
    harness.run();
    assert_eq!(harness.state().app.settings.theme, Some(ThemeMode::Light));
    assert_eq!(
        Settings::load_from(preferences.path()).unwrap().theme,
        Some(ThemeMode::Light),
        "the theme choice is saved to per-user preferences"
    );
    assert!(
        harness
            .state()
            .intents
            .iter()
            .any(|intent| matches!(intent, Intent::SetTheme(ThemeChoice::Light)))
    );
}
