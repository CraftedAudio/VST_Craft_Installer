// No console window for release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use vst_craft_installer::catalog::{Catalog, suite_status_with_found};
use vst_craft_installer::config::{APP_NAME, Config, VERSION};
use vst_craft_installer::github::Client;
use vst_craft_installer::manifest::Platform;
use vst_craft_installer::paths::{InstallDirs, preferences_dir, state_dir};
use vst_craft_installer::scan;
use vst_craft_installer::settings::Settings;
use vst_craft_installer::state::InstalledState;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!("{APP_NAME} {VERSION}");
            return Ok(());
        }
        // Prints the status of every suite without opening a window (for testing).
        Some("--list") => return list(),
        // From the installer's entry in Settings > Apps.
        #[cfg(windows)]
        Some("--uninstall") => {
            uninstall_self();
            return Ok(());
        }
        _ => {}
    }
    vst_craft_installer::setup::on_start();

    let (width, height, size_pinned) = window_size();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([width, height])
        .with_min_inner_size([1040.0, 680.0])
        .with_icon(window_icon());
    if !size_pinned {
        viewport = viewport.with_maximized(true);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::InstallerApp::new(cc)))),
    )
    .map_err(|e| anyhow::anyhow!("Could not open the window: {e}"))
}

/// The desktop composition is designed for 1400×860. A normal launch opens maximized, and the app
/// scales the layout to fit a smaller client area. `VST_CRAFT_UI_SIZE=1120x720` pins the size and
/// disables that fit zoom so the compact layout can be reviewed at exact dimensions.
fn window_size() -> (f32, f32, bool) {
    let Some(value) = std::env::var("VST_CRAFT_UI_SIZE").ok() else {
        return (1400.0, 860.0, false);
    };
    let Some((width, height)) = value.split_once('x') else {
        return (1400.0, 860.0, false);
    };
    match (width.parse::<f32>(), height.parse::<f32>()) {
        (Ok(width), Ok(height)) if width >= 1040.0 && height >= 680.0 => (width, height, true),
        _ => (1400.0, 860.0, false),
    }
}

/// The app icon (the waveform mark) for the title bar and taskbar.
fn window_icon() -> std::sync::Arc<eframe::egui::IconData> {
    let icon =
        vst_craft_installer::logos::decode_plain(vst_craft_installer::logos::APP_ICON_PNG, 256)
            .expect("embedded icon decodes");
    std::sync::Arc::new(eframe::egui::IconData {
        rgba: icon.rgba,
        width: icon.width,
        height: icon.height,
    })
}

/// Asks, then uninstalls the installer itself. Plug-ins stay installed.
#[cfg(windows)]
fn uninstall_self() {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

    let answer = MessageDialog::new()
        .set_title(format!("Uninstall {APP_NAME}"))
        .set_description(format!(
            "Uninstall {APP_NAME} from this PC?\n\nThe plug-ins you installed with it stay \
             installed. To remove plug-ins too, open {APP_NAME} first and use Remove… on each \
             suite."
        ))
        .set_level(MessageLevel::Info)
        .set_buttons(MessageButtons::YesNo)
        .show();
    if answer != MessageDialogResult::Yes {
        return;
    }
    let result = vst_craft_installer::setup::uninstall();
    let (level, text) = match &result {
        Ok(()) => (MessageLevel::Info, format!("{APP_NAME} was uninstalled.")),
        Err(e) => (
            MessageLevel::Error,
            format!("{APP_NAME} could not be fully uninstalled: {e:#}"),
        ),
    };
    MessageDialog::new()
        .set_title(format!("Uninstall {APP_NAME}"))
        .set_description(text)
        .set_level(level)
        .show();
    if result.is_ok() {
        vst_craft_installer::setup::delete_program_after_exit();
    }
}

fn list() -> anyhow::Result<()> {
    let config = Config::from_env();
    let client = Client::new(config.token.clone());
    let catalog = Catalog::load(&client, &config)?;
    let state_dir = state_dir()?;
    let standard = InstallDirs::standard()?;
    let preferences = preferences_dir()?;
    let configured =
        Settings::load_for_user(&preferences, Some(&state_dir))?.install_dirs(&standard);
    let state = InstalledState::load_from(&state_dir)?;
    let search = scan::search_dirs(&standard, &configured, &state);
    let found = scan::scan_ours(
        &catalog.manifest.suites,
        Platform::current(),
        &search,
        &state,
    );
    println!(
        "Latest release: {} ({})",
        catalog.manifest.tag, catalog.manifest.date
    );
    for suite in &catalog.manifest.suites {
        let status = suite_status_with_found(
            suite,
            &catalog.manifest.version,
            state.suites.get(&suite.id),
            Platform::current(),
            found.for_suite(&suite.id),
        );
        println!("  {:<20} {}", suite.name, status.label());
    }
    Ok(())
}
