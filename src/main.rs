// No console window for release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use crafted_audio_installer::catalog::{Catalog, suite_status};
use crafted_audio_installer::config::{APP_NAME, Config, VERSION};
use crafted_audio_installer::github::Client;
use crafted_audio_installer::manifest::Platform;
use crafted_audio_installer::paths::{InstallDirs, state_dir};
use crafted_audio_installer::settings::Settings;
use crafted_audio_installer::state::InstalledState;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!("{APP_NAME} {VERSION}");
            return Ok(());
        }
        // Prints the status of every suite without opening a window (for testing).
        Some("--list") => return list(),
        _ => {}
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([760.0, 640.0])
            .with_min_inner_size([520.0, 400.0])
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::InstallerApp::new(cc)))),
    )
    .map_err(|e| anyhow::anyhow!("Could not open the window: {e}"))
}

/// The Crafted Audio mark for the title bar and taskbar.
fn window_icon() -> std::sync::Arc<eframe::egui::IconData> {
    let icon = crafted_audio_installer::logos::decode_plain(
        crafted_audio_installer::logos::APP_ICON_PNG,
        256,
    )
    .expect("embedded icon decodes");
    std::sync::Arc::new(eframe::egui::IconData {
        rgba: icon.rgba,
        width: icon.width,
        height: icon.height,
    })
}

fn list() -> anyhow::Result<()> {
    let config = Config::from_env();
    let client = Client::new(config.token.clone());
    let catalog = Catalog::load(&client, &config)?;
    let state_dir = state_dir()?;
    let dirs = Settings::load_from(&state_dir)?.install_dirs(&InstallDirs::standard()?);
    let state = InstalledState::load_from(&state_dir)?;
    println!(
        "Latest release: {} ({})",
        catalog.manifest.tag, catalog.manifest.date
    );
    for suite in &catalog.manifest.suites {
        let status = suite_status(
            suite,
            &catalog.manifest.version,
            state.suites.get(&suite.id),
            Platform::current(),
            &dirs,
        );
        println!("  {:<20} {}", suite.name, status.label());
    }
    Ok(())
}
