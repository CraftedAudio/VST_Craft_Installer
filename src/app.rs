//! The window. Network and disk work runs on background threads that report back through a
//! channel; the UI only reads results.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;

use vn_installer_ui::{FolderSlot, InstallerUi, Intent, ThemeChoice};
use vst_craft_installer::catalog::{self, Catalog, Progress, SuiteStatus};
use vst_craft_installer::config::{APP_NAME, Config, VERSION};
use vst_craft_installer::daw;
use vst_craft_installer::github::Client;
use vst_craft_installer::logos;
use vst_craft_installer::manifest::{Platform, Plugin, Suite};
use vst_craft_installer::paths::{
    FolderKind, InstallDirs, preferences_dir, state_dir, suite_data_dirs,
};
use vst_craft_installer::plugin_info;
use vst_craft_installer::preview::PreviewCache;
use vst_craft_installer::scan::{self, ScanResult};
use vst_craft_installer::selfupdate::{self, Relaunch, Update};
use vst_craft_installer::settings::{Settings, ThemeMode};
use vst_craft_installer::setup::{self, Offer};
use vst_craft_installer::state::InstalledState;

mod intents;
mod view;

#[cfg(test)]
mod ui_tests;

const DAW_POLL: Duration = Duration::from_secs(3);
/// How long "Copy path" shows "Copied!" after a click.
const COPIED_FOR: Duration = Duration::from_millis(1500);

const EMBLEM_PIXELS: u32 = 156;

const APP_ICON_PIXELS: u32 = 148;

/// Height of the Crafted Audio wordmark in the sidebar footer.
const BRAND_HEIGHT: f32 = 25.0;

/// Development screenshot hook: set `VST_CRAFT_UI_CAPTURE=<png path>` to write a client-area
/// screenshot after the catalogue and selected preview are ready, then exit.
static CAPTURE_STARTED: OnceLock<Instant> = OnceLock::new();
static CAPTURE_REQUESTED: AtomicBool = AtomicBool::new(false);

enum Msg {
    Catalog(Result<Catalog, String>),
    SelfUpdate(Result<Option<Update>, String>),
    Daws(Vec<String>),
    Progress(Progress),
    Scan {
        generation: u64,
        result: ScanResult,
    },
    /// One suite of a job finished.
    SuiteDone {
        name: String,
        result: Result<(), String>,
    },
    JobDone,
    /// A line for the activity log.
    Log(String),
    SelfUpdateApplied(Result<Relaunch, String>),
}

#[derive(Clone)]
enum Action {
    Install(Vec<String>),
    /// Remove a suite's plugins; `data` also deletes the files its plugins saved.
    Uninstall {
        id: String,
        data: bool,
    },
}

struct Job {
    title: String,
    step: String,
    downloaded: Option<(u64, u64)>,
    cancel: Arc<AtomicBool>,
}

pub struct InstallerApp {
    config: Config,
    client: Client,
    /// The platform's standard folders (the default for new installs).
    standard_dirs: Result<InstallDirs, String>,
    state_dir: Result<PathBuf, String>,
    /// Per-user settings (theme and folders for new installs).
    preferences_dir: Result<PathBuf, String>,
    /// The folders the user picked for new installs, if any.
    settings: Settings,
    settings_error: Option<String>,
    /// The folder whose path was last copied, and when (for the "Copied!" label).
    copied: Option<(FolderKind, Instant)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    catalog: Option<Catalog>,
    loading: bool,
    load_error: Option<String>,
    installed: InstalledState,
    state_error: Option<String>,
    daws: Vec<String>,
    self_update: Option<Update>,
    self_update_error: Option<String>,
    /// Plug-ins found by the last completed scan of the configured and standard folders.
    scan: ScanResult,
    /// Fit the interface scale when maximized; disabled for exact-size design captures.
    fit_window_zoom: bool,
    /// Last maximized state handled by the fit logic. `None` until the backend reports it.
    zoom_maximized: Option<bool>,
    /// Only the newest scan may replace `scan`; slower, older scans are ignored.
    scan_generation: u64,
    scanning: bool,

    job: Option<Job>,
    /// Install action waiting for the user to confirm what will be installed.
    install_confirm: Option<Action>,
    /// Action waiting for "a DAW is running" confirmation.
    confirm: Option<(Action, Vec<String>)>,
    /// The "Remove <suite>" dialog, while open.
    remove: Option<RemoveDialog>,
    /// The offer to install this copy (Windows) or move it to Applications (macOS).
    setup: Option<SetupDialog>,
    log: Vec<(bool, String)>,
    /// Emblem textures by (suite id, dark theme); `None` when the suite has no emblem.
    emblems: HashMap<(String, bool), Option<egui::TextureHandle>>,
    /// The app icon in the side bar's brand lock-up.
    app_icon: Option<egui::TextureHandle>,
    /// The Crafted Audio logo (the company brand), for the light (`[0]`) and dark (`[1]`) theme.
    crafted_audio: [Option<egui::TextureHandle>; 2],
    /// Decoded interface previews, loaded on worker threads.
    previews: PreviewCache,
    /// Presentation state for the upstream installer-interface crate.
    ui: InstallerUi,
}

/// Uploads a decoded logo as a texture.
fn texture(ctx: &egui::Context, name: &str, logo: logos::Logo) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [logo.width as usize, logo.height as usize],
        &logo.rgba,
    );
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

impl InstallerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        InstallerUi::configure(&cc.egui_ctx);
        let config = Config::from_env();
        let client = Client::new(config.token.clone());
        let (tx, rx) = channel();
        let mut app = InstallerApp {
            standard_dirs: InstallDirs::standard().map_err(|e| format!("{e:#}")),
            state_dir: state_dir().map_err(|e| format!("{e:#}")),
            preferences_dir: preferences_dir().map_err(|e| format!("{e:#}")),
            settings: Settings::default(),
            settings_error: None,
            copied: None,
            config,
            client,
            tx,
            rx,
            catalog: None,
            loading: false,
            load_error: None,
            installed: InstalledState::default(),
            state_error: None,
            daws: Vec::new(),
            self_update: None,
            self_update_error: None,
            scan: ScanResult::default(),
            fit_window_zoom: std::env::var_os("VST_CRAFT_UI_SIZE").is_none(),
            zoom_maximized: None,
            scan_generation: 0,
            scanning: false,
            job: None,
            install_confirm: None,
            confirm: None,
            remove: None,
            setup: setup::offer().map(|offer| SetupDialog {
                offer,
                open: true,
                error: None,
            }),
            log: Vec::new(),
            emblems: HashMap::new(),
            app_icon: logos::decode_plain(logos::APP_ICON_PNG, APP_ICON_PIXELS)
                .map(|logo| texture(&cc.egui_ctx, "app-icon", logo)),
            crafted_audio: [false, true].map(|dark| {
                let png = logos::crafted_audio_png(dark);
                let logo = logos::decode(png, (BRAND_HEIGHT * 4.0) as u32)?;
                let name = if dark {
                    "crafted-audio-dark"
                } else {
                    "crafted-audio-light"
                };
                Some(texture(&cc.egui_ctx, name, logo))
            }),
            previews: PreviewCache::new(),
            ui: InstallerUi::new(),
        };
        app.reload_state();
        match app.preferences_dir.clone() {
            Ok(dir) => {
                let legacy = app.state_dir.as_ref().ok().cloned();
                match Settings::load_for_user(&dir, legacy.as_deref()) {
                    Ok(s) => app.settings = s,
                    Err(e) => app.settings_error = Some(format!("{e:#}")),
                }
            }
            Err(e) => app.settings_error = Some(format!("No preferences folder: {e}")),
        }
        if let Some(theme) = app.settings.theme {
            cc.egui_ctx.set_theme(theme_preference(theme));
        }
        if let Ok(theme) = std::env::var("VST_CRAFT_UI_THEME") {
            let mode = if theme.eq_ignore_ascii_case("light") {
                Some(ThemeMode::Light)
            } else if theme.eq_ignore_ascii_case("dark") {
                Some(ThemeMode::Dark)
            } else {
                None
            };
            if let Some(mode) = mode {
                cc.egui_ctx.set_theme(theme_preference(mode));
            }
        }
        // Pin the install-folder drawer for design-review captures.
        app.ui
            .set_folders_open(std::env::var_os("VST_CRAFT_UI_FOLDERS").is_some());
        app.refresh(&cc.egui_ctx);
        app.start_daw_watch(&cc.egui_ctx);
        app
    }

    /// The folders new installs go to: the user's choice, or the standard ones.
    fn new_dirs(&self) -> Option<InstallDirs> {
        let standard = self.standard_dirs.as_ref().ok()?;
        Some(self.settings.install_dirs(standard))
    }

    /// All plug-in folders worth looking in: the chosen and standard roots, other well-known
    /// system roots, and the folders remembered by already installed suites.
    fn search_dirs(&self) -> Vec<InstallDirs> {
        let (Ok(standard), Some(configured)) = (&self.standard_dirs, self.new_dirs()) else {
            return Vec::new();
        };
        scan::search_dirs(standard, &configured, &self.installed)
    }

    /// Walks the plug-in folders on a worker thread. Results from superseded scans are ignored.
    fn start_scan(&mut self, ctx: &egui::Context) {
        let Some(catalog) = self.catalog.clone() else {
            self.scan = ScanResult::default();
            self.scanning = false;
            return;
        };
        let search = self.search_dirs();
        let installed = self.installed.clone();
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        self.scanning = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            // Only our builds count: a same-named plug-in from another vendor is ignored.
            let result = scan::scan_ours(
                &catalog.manifest.suites,
                Platform::current(),
                &search,
                &installed,
            );
            let _ = tx.send(Msg::Scan { generation, result });
            ctx.request_repaint();
        });
    }

    /// True when there are plug-ins on disk that an Uninstall action should remove.
    fn can_uninstall(&self, suite_id: &str) -> bool {
        self.installed
            .suites
            .get(suite_id)
            .is_some_and(|suite| suite.any_present())
            || !self.scan.for_suite(suite_id).is_empty()
    }

    fn set_theme(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        ctx.set_theme(theme_preference(mode));
        // `set_theme` is called after this frame's UI was built, so ask for the next frame to
        // paint the newly selected palette instead of waiting for the next mouse move.
        ctx.request_repaint();
        self.settings.theme = Some(mode);
        let saved = match &self.preferences_dir {
            Ok(dir) => self.settings.save_to(dir).map_err(|e| format!("{e:#}")),
            Err(e) => Err(e.clone()),
        };
        match saved {
            Ok(()) => self.settings_error = None,
            Err(e) => {
                self.settings_error = Some(format!("Could not save the theme: {e}"));
            }
        }
    }

    /// Shows a folder picker (with "New folder") for one of the install folders, and saves the
    /// choice.
    fn pick_folder(&mut self, kind: FolderKind, frame: &eframe::Frame) {
        let (Some(mut dirs), Ok(preferences_dir)) = (self.new_dirs(), self.preferences_dir.clone())
        else {
            return;
        };
        let current = dirs.get(kind).clone();
        // Start in the current folder, or the nearest parent that exists.
        let start = current
            .ancestors()
            .find(|p| p.is_dir())
            .map(Path::to_path_buf);
        let mut dialog = rfd::FileDialog::new()
            .set_title(format!("Folder for {}", kind.label()))
            .set_can_create_directories(true)
            .set_parent(frame);
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        let Some(picked) = dialog.pick_folder() else {
            return;
        };
        *dirs.get_mut(kind) = picked;
        self.save_folders(dirs, &preferences_dir);
    }

    /// Sets one folder back to the standard one.
    fn reset_folder(&mut self, kind: FolderKind) {
        let (Some(mut dirs), Ok(standard), Ok(preferences_dir)) = (
            self.new_dirs(),
            self.standard_dirs.clone(),
            self.preferences_dir.clone(),
        ) else {
            return;
        };
        *dirs.get_mut(kind) = standard.get(kind).clone();
        self.save_folders(dirs, &preferences_dir);
    }

    fn save_folders(&mut self, dirs: InstallDirs, preferences_dir: &Path) {
        let standard = self.standard_dirs.as_ref().ok();
        // Stored only when it differs from the standard folders, so a later change to the
        // standard folders (e.g. a new installer version) still applies to everyone else.
        let settings = Settings {
            folders: (Some(&dirs) != standard).then_some(dirs),
            ..self.settings.clone()
        };
        match settings.save_to(preferences_dir) {
            Ok(()) => {
                self.settings = settings;
                self.settings_error = None;
            }
            Err(e) => self.settings_error = Some(format!("Could not save the folders: {e:#}")),
        }
    }

    fn reload_state(&mut self) {
        let result = match &self.state_dir {
            Ok(dir) => InstalledState::load_from(dir).map_err(|e| format!("{e:#}")),
            Err(e) => Err(e.clone()),
        };
        match result {
            Ok(s) => {
                self.installed = s;
                self.state_error = None;
            }
            Err(e) => self.state_error = Some(e),
        }
    }

    /// Fetches the plugin manifest and checks for an installer update.
    fn refresh(&mut self, ctx: &egui::Context) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.load_error = None;
        self.reload_state();

        let (client, config, tx, ctx2) = (
            self.client.clone(),
            self.config.clone(),
            self.tx.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            let r = Catalog::load(&client, &config).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Catalog(r));
            ctx2.request_repaint();
        });

        let (client, repo, tx, ctx2) = (
            self.client.clone(),
            self.config.installer_repo.clone(),
            self.tx.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            let r = selfupdate::check(&client, &repo).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::SelfUpdate(r));
            ctx2.request_repaint();
        });
    }

    fn start_daw_watch(&self, ctx: &egui::Context) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut last = None;
            loop {
                let now = daw::running_daws();
                if last.as_ref() != Some(&now) {
                    if tx.send(Msg::Daws(now.clone())).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                    last = Some(now);
                }
                std::thread::sleep(DAW_POLL);
            }
        });
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Catalog(r) => {
                    self.loading = false;
                    match r {
                        Ok(c) => {
                            self.catalog = Some(c);
                            self.sync_ui_selection();
                            self.start_scan(ctx);
                        }
                        Err(e) => self.load_error = Some(e),
                    }
                }
                Msg::SelfUpdate(r) => match r {
                    Ok(u) => {
                        self.self_update = u;
                        self.self_update_error = None;
                    }
                    // Not fatal: the installer repo may have no release yet.
                    Err(e) => self.self_update_error = Some(e),
                },
                Msg::Daws(d) => self.daws = d,
                Msg::Scan { generation, result } => {
                    if generation == self.scan_generation {
                        self.scan = result;
                        self.scanning = false;
                    }
                }
                Msg::Progress(p) => {
                    if let Some(job) = &mut self.job {
                        match p {
                            Progress::Downloading { done, total } => {
                                job.downloaded = Some((done, total))
                            }
                            Progress::Step(s) => {
                                job.downloaded = None;
                                job.step = s;
                            }
                        }
                    }
                }
                Msg::SuiteDone { name, result } => {
                    match result {
                        Ok(()) => self.log.push((true, format!("{name}: done"))),
                        Err(e) => self.log.push((false, format!("{name}: {e}"))),
                    }
                    self.reload_state();
                }
                Msg::Log(line) => self.log.push((true, line)),
                Msg::JobDone => {
                    self.job = None;
                    self.reload_state();
                    self.start_scan(ctx);
                }
                Msg::SelfUpdateApplied(r) => {
                    self.job = None;
                    match r.and_then(|relaunch| relaunch.spawn().map_err(|e| format!("{e:#}"))) {
                        Ok(()) => std::process::exit(0),
                        Err(e) => self
                            .log
                            .push((false, format!("Installer update failed: {e}"))),
                    }
                }
            }
        }
    }

    /// Scale the 1400×860 design to the client area when the window enters the maximized state.
    /// Restoring returns to 100%. `inner_rect` is in scaled points, so undo the current zoom to
    /// get the native window size. Only a maximize-state transition may start a new calculation:
    /// the backend reports the new client size a frame or two after a zoom change, and fitting
    /// against those stale sizes would oscillate. Design captures disable this entirely.
    fn fit_window_zoom(&mut self, ctx: &egui::Context) {
        if !self.fit_window_zoom {
            return;
        }
        let (size, maximized) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.inner_rect.map(|rect| rect.size()),
                viewport.maximized,
            )
        });
        let current = ctx.zoom_factor();
        if let Some(target) = next_window_zoom(&mut self.zoom_maximized, current, size, maximized) {
            if std::env::var_os("VST_CRAFT_UI_DEBUG_ZOOM").is_some() {
                eprintln!(
                    "zoom fit: maximized={maximized:?} inner={size:?} current={current:.3} \
                     target={target:.3}"
                );
            }
            ctx.set_zoom_factor(target);
            ctx.request_repaint();
        }
    }

    fn capture_if_requested(&mut self, ctx: &egui::Context) {
        let Ok(path) = std::env::var("VST_CRAFT_UI_CAPTURE") else {
            return;
        };
        if self.catalog.is_none() || CAPTURE_REQUESTED.load(Ordering::Relaxed) {
            return;
        }
        // Pin an install prompt for design-review captures. This is screenshot-only and never
        // starts a download: it is the same state the Install buttons queue.
        if self.install_confirm.is_none()
            && let Ok(dialog) = std::env::var("VST_CRAFT_UI_DIALOG")
        {
            match dialog.as_str() {
                "install-all" => {
                    let ids: Vec<String> = self
                        .catalog
                        .as_ref()
                        .into_iter()
                        .flat_map(|catalog| &catalog.manifest.suites)
                        .filter(|suite| {
                            matches!(self.status_of(&suite.id), Some(SuiteStatus::NotInstalled))
                        })
                        .map(|suite| suite.id.clone())
                        .collect();
                    if !ids.is_empty() {
                        self.install_confirm = Some(Action::Install(ids));
                        ctx.request_repaint();
                    }
                }
                "install-suite" => {
                    if let Some(id) = self.ui.selected_suite_id().map(str::to_owned) {
                        self.install_confirm = Some(Action::Install(vec![id]));
                        ctx.request_repaint();
                    }
                }
                _ => {}
            }
        }
        let started = CAPTURE_STARTED.get_or_init(Instant::now);
        if started.elapsed() < Duration::from_millis(700) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if let Some(suite) = self
            .ui
            .selected_suite_id()
            .map(str::to_owned)
            .and_then(|id| {
                self.catalog
                    .as_ref()
                    .and_then(|catalog| catalog.suite(&id))
                    .cloned()
            })
            && let Some(plugin) = self.ui.selected_plugin_name(&suite.id).map(str::to_owned)
            && let Some(info) = plugin_info::lookup(&suite.id, &plugin)
            && self.previews.texture(&info.preview).is_none()
            && self.previews.error(&info.preview).is_none()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }

        CAPTURE_REQUESTED.store(true, Ordering::Relaxed);
        let destination = PathBuf::from(path);
        ctx.request_screenshot(move |screenshot| {
            let [width, height] = screenshot.size;
            let pixels = screenshot.as_raw().to_vec();
            let result = image::RgbaImage::from_raw(width as u32, height as u32, pixels)
                .ok_or_else(|| "screenshot has an invalid size".to_owned())
                .and_then(|image| {
                    if let Some(parent) = destination.parent() {
                        std::fs::create_dir_all(parent).map_err(|error| {
                            format!("could not create {}: {error}", parent.display())
                        })?;
                    }
                    image.save(&destination).map_err(|error| {
                        format!("could not save {}: {error}", destination.display())
                    })
                });
            let ok = result.is_ok();
            match result {
                Ok(()) => eprintln!("UI screenshot saved to {}", destination.display()),
                Err(error) => eprintln!("UI screenshot failed: {error}"),
            }
            std::process::exit(if ok { 0 } else { 1 });
        });
        ctx.request_repaint();
    }

    /// Runs an action, asking first if a DAW is running.
    fn request(&mut self, action: Action, ctx: &egui::Context) {
        let running = daw::running_daws();
        self.daws = running.clone();
        if running.is_empty() {
            self.run(action, ctx);
        } else {
            self.confirm = Some((action, running));
        }
    }

    fn run(&mut self, action: Action, ctx: &egui::Context) {
        let (Some(catalog), Some(dirs), Ok(state_dir)) = (
            self.catalog.clone(),
            self.new_dirs(),
            self.state_dir.clone(),
        ) else {
            return;
        };
        let uninstall_search = self.search_dirs();
        let cancel = Arc::new(AtomicBool::new(false));
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        let name_of = |id: &str| {
            catalog
                .suite(id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| id.to_owned())
        };

        let title = match &action {
            Action::Install(ids) if ids.len() == 1 => format!("Installing {}", name_of(&ids[0])),
            Action::Install(ids) => format!("Installing {} suites", ids.len()),
            Action::Uninstall { id, .. } => format!("Uninstalling {}", name_of(id)),
        };
        self.job = Some(Job {
            title,
            step: String::new(),
            downloaded: None,
            cancel: cancel.clone(),
        });

        std::thread::spawn(move || {
            let send = |m: Msg| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            match action {
                Action::Install(ids) => {
                    for id in ids {
                        if cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        let name = catalog
                            .suite(&id)
                            .map(|s| s.name.clone())
                            .unwrap_or(id.clone());
                        let result = catalog::install_suite(
                            &client,
                            &catalog,
                            &id,
                            &dirs,
                            &state_dir,
                            &cancel,
                            &mut |p| send(Msg::Progress(p)),
                        )
                        .map(|_| ())
                        .map_err(|e| format!("{e:#}"));
                        send(Msg::SuiteDone { name, result });
                    }
                }
                Action::Uninstall { id, data } => {
                    let Some(suite) = catalog.suite(&id) else {
                        send(Msg::JobDone);
                        return;
                    };
                    send(Msg::Progress(Progress::Step(format!(
                        "Uninstalling {}",
                        suite.name
                    ))));
                    // All configured, standard, system and remembered folders: older records
                    // without folders were installed in the standard one, and hand-copied
                    // plug-ins can be anywhere the scanner looked.
                    let result = catalog::remove_suite(suite, &uninstall_search, &state_dir, data)
                        .map(|lines| {
                            for line in lines {
                                send(Msg::Log(line));
                            }
                        })
                        .map_err(|e| format!("{e:#}"));
                    send(Msg::SuiteDone {
                        name: suite.name.clone(),
                        result,
                    });
                }
            }
            send(Msg::JobDone);
        });
    }

    fn apply_self_update(&mut self, ctx: &egui::Context) {
        let Some(update) = self.self_update.clone() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            title: format!("Updating the installer to v{}", update.version),
            step: "Downloading".to_owned(),
            downloaded: None,
            cancel: cancel.clone(),
        });
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = selfupdate::apply(&client, &update, &cancel, &mut |done, total| {
                let _ = tx.send(Msg::Progress(Progress::Downloading { done, total }));
                ctx.request_repaint();
            })
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::SelfUpdateApplied(r));
            ctx.request_repaint();
        });
    }

    /// Decodes and uploads the suite emblems for the current theme the first time they're needed.
    fn load_emblems(&mut self, ctx: &egui::Context, dark: bool) {
        let Some(catalog) = &self.catalog else { return };
        for suite in &catalog.manifest.suites {
            self.emblems
                .entry((suite.id.clone(), dark))
                .or_insert_with(|| {
                    let logo =
                        logos::decode_plain(logos::emblem_png(&suite.id, dark)?, EMBLEM_PIXELS)?;
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [logo.width as usize, logo.height as usize],
                        &logo.rgba,
                    );
                    let name = format!(
                        "emblem-{}-{}",
                        suite.id,
                        if dark { "dark" } else { "light" }
                    );
                    Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
                });
        }
    }

    /// Keep the upstream interface's selection valid after the catalogue changes.
    ///
    /// The environment overrides pin a suite or plug-in for design-review captures.
    fn sync_ui_selection(&mut self) {
        let requested_suite = std::env::var("VST_CRAFT_UI_SUITE").ok();
        let requested_plugin = std::env::var("VST_CRAFT_UI_PLUGIN").ok();
        let Some(catalog) = self.catalog_view() else {
            return;
        };
        self.ui.ensure_selection(
            &catalog,
            requested_suite.as_deref(),
            requested_plugin.as_deref(),
        );
    }

    fn status_of(&self, suite_id: &str) -> Option<SuiteStatus> {
        let catalog = self.catalog.as_ref()?;
        let suite = catalog.suite(suite_id)?;
        Some(catalog::suite_status_with_found(
            suite,
            &catalog.manifest.version,
            self.installed.suites.get(suite_id),
            Platform::current(),
            self.scan.for_suite(suite_id),
        ))
    }

    // ---------------------------------------------------------------- drawing

    /// Opens the uninstall dialog with what there is to remove.
    fn open_remove(&mut self, id: String) {
        let Some(suite) = self.catalog.as_ref().and_then(|c| c.suite(&id)) else {
            return;
        };
        let plugins = self.can_uninstall(&id);
        let data: Vec<(PathBuf, u64)> = suite_data_dirs(&suite.name)
            .into_iter()
            .filter(|d| d.exists())
            .map(|d| {
                let size = dir_size(&d);
                (d, size)
            })
            .collect();
        self.remove = Some(RemoveDialog {
            name: suite.name.clone(),
            id,
            plugins,
            data,
        });
    }

    /// Starts the installed (or moved) copy and quits, or shows why it couldn't.
    fn relaunch(&mut self, result: anyhow::Result<Relaunch>) {
        match result.and_then(|relaunch| relaunch.spawn()) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                if let Some(dialog) = &mut self.setup {
                    dialog.error = Some(format!("{e:#}"));
                }
            }
        }
    }
}

/// Choose a new window-fit zoom only when the maximize state changes.
///
/// Window managers report the client rect a frame or two after a zoom change. Fitting against
/// that stale rect caused a runaway zoom loop, so repeated frames in the same state are ignored.
fn next_window_zoom(
    last_maximized: &mut Option<bool>,
    current: f32,
    size: Option<egui::Vec2>,
    maximized: Option<bool>,
) -> Option<f32> {
    let maximized = maximized?;
    if *last_maximized == Some(maximized) {
        return None;
    }
    if maximized {
        let size = size?;
        *last_maximized = Some(true);
        let target = fit_zoom(size * current);
        ((target - current).abs() > 0.005).then_some(target)
    } else {
        *last_maximized = Some(false);
        ((current - 1.0).abs() > 0.005).then_some(1.0)
    }
}

/// The offer to install this copy (Windows) or move it to Applications (macOS).
struct SetupDialog {
    offer: Offer,
    /// The dialog is showing; otherwise a banner offers to show it again.
    open: bool,
    error: Option<String>,
}

/// What the "Remove <suite>" dialog offers.
struct RemoveDialog {
    id: String,
    name: String,
    /// There are plugins to remove (installed by us, or copied by hand).
    plugins: bool,
    /// Folders with files the plugins saved, and their sizes.
    data: Vec<(PathBuf, u64)>,
}

/// Total size of the files under `path` (symlinks are not followed).
fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path)
        .map(|entries| entries.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

impl eframe::App for InstallerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.previews.poll(ctx);
        self.handle_messages(ctx);
        self.fit_window_zoom(ctx);
        self.capture_if_requested(ctx);
        // Files can be added or removed by hand while the window is in the background. Refresh
        // the scan when the user comes back instead of walking the plug-in folders every frame.
        let refocused = ctx.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::WindowFocused(true)))
        });
        if refocused && self.job.is_none() && self.catalog.is_some() {
            self.start_scan(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dark = ctx.theme() == egui::Theme::Dark;
        self.load_emblems(&ctx, dark);
        let view = self.installer_view(&ctx);
        if let Some(catalog) = view.catalog.as_ref() {
            let requested_suite = std::env::var("VST_CRAFT_UI_SUITE").ok();
            let requested_plugin = std::env::var("VST_CRAFT_UI_PLUGIN").ok();
            self.ui.ensure_selection(
                catalog,
                requested_suite.as_deref(),
                requested_plugin.as_deref(),
            );
        }
        let mut intents = Vec::new();
        self.ui.show(ui, &view, &mut intents);
        self.handle_intents(intents, &ctx, frame);
        if self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn theme_preference(mode: ThemeMode) -> egui::ThemePreference {
    match mode {
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::Dark => egui::ThemePreference::Dark,
    }
}

fn join_running(daws: &[String]) -> String {
    match daws {
        [one] => format!("{one} is"),
        many => format!("{} are", many.join(", ")),
    }
}

fn folder_kind(slot: FolderSlot) -> FolderKind {
    match slot {
        FolderSlot::Vst3 => FolderKind::Vst3,
        FolderSlot::Clap => FolderKind::Clap,
        FolderSlot::Guides => FolderKind::Guides,
    }
}

fn fit_zoom(client_size: egui::Vec2) -> f32 {
    if client_size.x <= 0.0 || client_size.y <= 0.0 {
        return 1.0;
    }
    (client_size.x / 1400.0)
        .min(client_size.y / 860.0)
        .clamp(0.78, 2.0)
}

fn open_folder(path: &Path) {
    let _ = open::that(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fit_waits_for_the_maximize_state_to_change() {
        let mut last_maximized = None;
        let large = Some(egui::vec2(2560.0, 1369.0));
        let target = next_window_zoom(&mut last_maximized, 1.0, large, Some(true))
            .expect("the first maximized frame fits the design");
        assert!((target - 1.592).abs() < 0.002);

        // These are the stale post-zoom frames that caused the runaway loop: same maximize
        // state, even with the client rect or zoom value lagging behind.
        assert_eq!(
            next_window_zoom(&mut last_maximized, target, large, Some(true)),
            None
        );
        assert_eq!(
            next_window_zoom(&mut last_maximized, 2.0, large, Some(true)),
            None
        );

        assert_eq!(
            next_window_zoom(&mut last_maximized, target, None, Some(false)),
            Some(1.0)
        );
        assert_eq!(
            next_window_zoom(&mut last_maximized, 1.0, None, Some(false)),
            None
        );
        let again = next_window_zoom(&mut last_maximized, 1.0, large, Some(true)).unwrap();
        assert!((again - target).abs() < 0.0001);
    }

    #[test]
    fn window_fit_waits_while_the_maximize_state_is_unknown() {
        let mut last_maximized = None;
        assert_eq!(
            next_window_zoom(
                &mut last_maximized,
                1.0,
                Some(egui::vec2(1400.0, 860.0)),
                None
            ),
            None
        );
        assert_eq!(last_maximized, None);
    }
}
