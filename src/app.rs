//! The window. Network and disk work runs on background threads that report back through a
//! channel; the UI only reads results.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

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
use vst_craft_installer::ui::{self, ButtonKind, Icon, Palette, Weight};

mod rack_ui;

const DAW_POLL: Duration = Duration::from_secs(3);
/// How long "Copy path" shows "Copied!" after a click.
const COPIED_FOR: Duration = Duration::from_millis(1500);

const EMBLEM_PIXELS: u32 = 156;

/// The app icon in the side bar's brand lock-up.
const APP_ICON_HEIGHT: f32 = 37.0;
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
    /// The suite selected in the side bar.
    selected_suite: Option<String>,
    /// The plug-in selected for each suite, remembered when moving between suites.
    selected_plugins: HashMap<String, String>,
    /// The search text for the plug-in browser.
    plugin_query: String,
    /// Decoded interface previews, loaded on worker threads.
    previews: PreviewCache,
    /// Scroll the selected plug-in into view on the next rendered list.
    scroll_plugin_into_view: bool,
    /// Focus this plug-in's row after the list is rendered (search / keyboard navigation).
    focus_plugin: Option<String>,
    /// The search field had focus last frame; used to clear it when Escape also drops egui's focus.
    search_was_focused: bool,
    /// Whether the install-folder panel is expanded.
    folders_open: bool,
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
        ui::configure(&cc.egui_ctx);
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
                desktop: true,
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
            selected_suite: None,
            selected_plugins: HashMap::new(),
            plugin_query: String::new(),
            previews: PreviewCache::new(),
            scroll_plugin_into_view: false,
            focus_plugin: None,
            search_was_focused: false,
            folders_open: false,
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
        app.folders_open = std::env::var_os("VST_CRAFT_UI_FOLDERS").is_some();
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
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        self.scanning = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = scan::scan(&catalog.manifest.suites, Platform::current(), &search);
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
                            self.ensure_selection();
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
                    if let Some(id) = self.selected_suite.clone() {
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
        if let Some(suite) = self.selected_suite.clone().and_then(|id| {
            self.catalog
                .as_ref()
                .and_then(|catalog| catalog.suite(&id))
                .cloned()
        }) && let Some(plugin) = self.selected_plugins.get(&suite.id).cloned()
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

    /// Keeps the selected suite and plug-in pointing at things that exist in the current release.
    fn ensure_selection(&mut self) {
        let Some(catalog) = self.catalog.as_ref() else {
            self.selected_suite = None;
            return;
        };
        if let Ok(requested) = std::env::var("VST_CRAFT_UI_SUITE")
            && catalog.suite(requested.as_str()).is_some()
        {
            self.selected_suite = Some(requested);
        }
        let platform = Platform::current();
        let suite_has_plugins = |suite: &Suite| suite.plugins_for(platform).next().is_some();
        let current_ok = self
            .selected_suite
            .as_deref()
            .and_then(|id| catalog.suite(id))
            .filter(|suite| suite_has_plugins(suite));
        let suite_id = current_ok
            .map(|suite| suite.id.clone())
            .or_else(|| {
                catalog
                    .manifest
                    .suites
                    .iter()
                    .find(|suite| suite.id == "breakers" && suite_has_plugins(suite))
                    .map(|suite| suite.id.clone())
            })
            .or_else(|| {
                catalog
                    .manifest
                    .suites
                    .iter()
                    .find(|suite| suite_has_plugins(suite))
                    .or_else(|| catalog.manifest.suites.first())
                    .map(|suite| suite.id.clone())
            });
        self.selected_suite = suite_id.clone();

        let Some(suite_id) = suite_id else {
            return;
        };
        let names: Vec<String> = catalog
            .suite(&suite_id)
            .into_iter()
            .flat_map(|suite| suite.plugins_for(platform))
            .map(|plugin| plugin.name.clone())
            .collect();
        let chosen = self
            .selected_plugins
            .get(&suite_id)
            .filter(|name| names.contains(name))
            .cloned()
            .or_else(|| {
                plugin_info::default_plugin(&suite_id)
                    .filter(|name| names.iter().any(|existing| existing == name))
                    .map(str::to_owned)
            })
            .or_else(|| names.first().cloned());
        if let Some(name) = chosen {
            self.selected_plugins.insert(suite_id, name);
        }
        if let Ok(requested) = std::env::var("VST_CRAFT_UI_PLUGIN")
            && let Some(suite_id) = self.selected_suite.clone()
            && catalog
                .suite(&suite_id)
                .is_some_and(|suite| suite.plugins.iter().any(|plugin| plugin.name == requested))
        {
            self.selected_plugins.insert(suite_id, requested);
        }
    }

    /// Changes the selected suite, clears the search and selects that suite's remembered plug-in.
    fn select_suite(&mut self, suite_id: &str) {
        if self.selected_suite.as_deref() == Some(suite_id) {
            return;
        }
        self.selected_suite = Some(suite_id.to_owned());
        self.plugin_query.clear();
        self.focus_plugin = None;
        self.ensure_selection();
        self.scroll_plugin_into_view = true;
    }

    fn select_plugin(&mut self, suite_id: &str, name: &str, scroll: bool) {
        if self.selected_plugins.get(suite_id).map(String::as_str) == Some(name) {
            return;
        }
        self.selected_plugins
            .insert(suite_id.to_owned(), name.to_owned());
        if scroll {
            self.scroll_plugin_into_view = true;
        }
    }

    /// Plug-ins for this platform that match the current browser search.
    fn visible_plugins<'a>(&self, suite: &'a Suite) -> Vec<&'a Plugin> {
        let query = self.plugin_query.trim().to_lowercase();
        let terms: Vec<&str> = query.split_whitespace().collect();
        suite
            .plugins_for(Platform::current())
            .filter(|plugin| {
                if terms.is_empty() {
                    return true;
                }
                let info = plugin_info::lookup(&suite.id, &plugin.name);
                let haystack = format!(
                    "{} {} {} {}",
                    plugin.name,
                    plugin.series.as_deref().unwrap_or(""),
                    info.map(|info| info.role.as_str()).unwrap_or(""),
                    info.map(|info| info.description.as_str()).unwrap_or("")
                )
                .to_lowercase();
                terms.iter().all(|term| haystack.contains(term))
            })
            .collect()
    }

    fn selected_plugin<'a>(&self, suite: &'a Suite) -> Option<&'a Plugin> {
        let name = self.selected_plugins.get(&suite.id)?;
        suite
            .plugins_for(Platform::current())
            .find(|plugin| &plugin.name == name)
    }

    fn selected_suite<'a>(&self, catalog: &'a Catalog) -> Option<&'a Suite> {
        catalog
            .manifest
            .suites
            .iter()
            .find(|suite| Some(suite.id.as_str()) == self.selected_suite.as_deref())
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

    fn banners(&mut self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) {
        let info = ui.visuals().hyperlink_color;
        let warning = ui.visuals().warn_fg_color;
        let danger = ui.visuals().error_fg_color;
        if let Some(dialog) = self.setup.as_ref().filter(|d| !d.open) {
            banner(ui, info, |ui| {
                let (text, button) = match &dialog.offer {
                    Offer::Install {
                        installed: None, ..
                    } => (
                        format!("{APP_NAME} isn't installed on this PC."),
                        "Install…",
                    ),
                    Offer::Install { .. } => (
                        format!("This is a downloaded copy of {APP_NAME}."),
                        "Installed copy…",
                    ),
                    Offer::MoveToApplications { .. } => (
                        format!("{APP_NAME} isn't in Applications."),
                        "Move to Applications…",
                    ),
                };
                ui.label(text);
                if ui.button(button).clicked() {
                    actions.push(UiAction::SetupShow);
                }
                if ui.small_button("Dismiss").clicked() {
                    actions.push(UiAction::SetupDismiss);
                }
            });
        }
        if let Some(update) = &self.self_update {
            banner(ui, info, |ui| {
                ui.label(format!("Installer v{} is available.", update.version));
                if ui
                    .add_enabled(self.job.is_none(), egui::Button::new("Update installer"))
                    .clicked()
                {
                    actions.push(UiAction::SelfUpdate);
                }
                if !update.release_url.is_empty() && ui.link("Release notes").clicked() {
                    let _ = open::that(&update.release_url);
                }
            });
        }
        if !self.daws.is_empty() {
            banner(ui, warning, |ui| {
                ui.label(format!(
                    "{} running. Close it before installing so plugin files aren't in use, \
                     then rescan plugins when you reopen it.",
                    join_running(&self.daws)
                ));
            });
        }
        if self.config.token.is_some() {
            ui.label(
                RichText::new("Using the access token from VST_CRAFT_TOKEN / GITHUB_TOKEN.")
                    .weak()
                    .small(),
            );
        }
        for e in [&self.load_error, &self.state_error].into_iter().flatten() {
            banner(ui, danger, |ui| {
                ui.label(e);
            });
        }
        if let Err(e) = &self.standard_dirs {
            banner(ui, danger, |ui| {
                ui.label(format!("No install folders: {e}"));
            });
        }
        if let Some(e) = &self.settings_error {
            let pal = Palette::for_dark(ui.visuals().dark_mode);
            if banner_with_dismiss(ui, danger, e, &pal) {
                actions.push(UiAction::DismissSettingsError);
            }
        }
    }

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
            // Nothing but saved files: deleting them is the only thing to do.
            delete_data: !plugins,
            id,
            plugins,
            data,
        });
    }

    /// Offers to install this copy on the PC (Windows) or move it to Applications (macOS).
    fn setup_dialog(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let busy = self.job.is_some();
        let Some(dialog) = self.setup.as_mut().filter(|d| d.open) else {
            return;
        };
        let pal = Palette::for_dark(ctx.theme() == egui::Theme::Dark);
        let modal = egui::Modal::new(egui::Id::unique("setup-offer"))
            .frame(ui::modal_frame(&pal))
            .backdrop_color(ui::modal_backdrop(&pal))
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                let mut accept = None;
                let mut open_installed = None;
                match &dialog.offer {
                    Offer::Install { from, installed } => {
                        let from = from.display();
                        match installed {
                            None => {
                                ui.heading(format!("Install {APP_NAME} on this PC?"));
                                ui.label(format!(
                                    "It's running from {from}. Installing puts it in Program Files \
                                 with a Start menu shortcut, so it's easy to find whenever you \
                                 want to check for plug-in updates. It keeps itself up to date \
                                 there."
                                ));
                                accept = Some("Install".to_owned());
                            }
                            Some(copy) if copy.is_current() => {
                                ui.heading(format!("{APP_NAME} is already installed"));
                                let version = copy.version.as_ref().map(|v| format!(" {v}"));
                                ui.label(format!(
                                "Version{} is installed on this PC, in Program Files. This is a \
                                 downloaded copy (v{VERSION}, in {from}); use the installed one \
                                 from the Start menu instead.",
                                version.unwrap_or_default()
                            ));
                                open_installed = Some(copy.exe.clone());
                            }
                            Some(copy) => {
                                ui.heading(format!("Update the installed {APP_NAME}?"));
                                let version = match &copy.version {
                                    Some(v) => format!("Version {v} is"),
                                    None => "An older version is".to_owned(),
                                };
                                ui.label(format!(
                                    "{version} installed on this PC. Install this one (v{VERSION}, \
                                 from {from}) in its place?"
                                ));
                                accept = Some(format!("Install v{VERSION}"));
                                open_installed = Some(copy.exe.clone());
                            }
                        }
                        if accept.is_some() {
                            ui.add_space(4.0);
                            ui.checkbox(&mut dialog.desktop, "Add a shortcut to the desktop");
                            ui.label(
                            RichText::new(
                                "Afterwards you can delete the downloaded copy. To uninstall the \
                                 installer later, use Settings > Apps; your plug-ins stay \
                                 installed.",
                            )
                            .weak()
                            .small(),
                        );
                        }
                    }
                    Offer::MoveToApplications { from, translocated } => {
                        ui.heading(format!("Move {APP_NAME} to Applications?"));
                        let folder = from.parent().unwrap_or(from).display();
                        ui.label(format!(
                            "It's running from {folder}. In Applications it's easy to find in \
                         Launchpad and Spotlight whenever you want to check for plug-in updates, \
                         and it can keep itself up to date."
                        ));
                        if *translocated {
                            ui.label(
                                RichText::new(
                                    "macOS is running it from a temporary read-only copy, so it \
                                 can't update itself from here. Afterwards you can delete the \
                                 copy in Downloads.",
                                )
                                .weak()
                                .small(),
                            );
                        }
                        accept = Some("Move to Applications".to_owned());
                    }
                }
                if let Some(e) = &dialog.error {
                    ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
                }
                if busy {
                    ui.label(
                        RichText::new("Wait for the current download or install to finish first.")
                            .weak()
                            .small(),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if let Some(label) = accept
                        && ui.add_enabled(!busy, egui::Button::new(label)).clicked()
                    {
                        actions.push(UiAction::SetupAccept);
                    }
                    if let Some(exe) = open_installed
                        && ui
                            .add_enabled(!busy, egui::Button::new("Open the installed one"))
                            .clicked()
                    {
                        actions.push(UiAction::SetupOpenInstalled(exe));
                    }
                    if ui.button("Not now").clicked() {
                        actions.push(UiAction::SetupLater);
                    }
                });
            });
        if modal.should_close() {
            actions.push(UiAction::SetupLater);
        }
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

    fn remove_dialog(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let Some(dialog) = &mut self.remove else {
            return;
        };
        let name = dialog.name.clone();
        let pal = Palette::for_dark(ctx.theme() == egui::Theme::Dark);
        let modal = egui::Modal::new(egui::Id::unique("remove-suite"))
            .frame(ui::modal_frame(&pal))
            .backdrop_color(ui::modal_backdrop(&pal))
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                if dialog.plugins {
                    ui.heading(format!("Uninstall {name}?"));
                    ui.label(format!(
                    "This uninstalls the {name} plug-ins (VST3 and CLAP) and their user guides. \
                     Projects that use them will open without them until you install them again."
                ));
                } else {
                    ui.heading(format!("Delete saved files for {name}?"));
                    ui.label(format!(
                        "The {name} plug-ins aren't installed, but they left files."
                    ));
                }
                ui.add_space(6.0);

                if dialog.data.is_empty() {
                    ui.label(
                        RichText::new(format!("No saved files were found for {name}.")).weak(),
                    );
                } else {
                    if dialog.plugins {
                        ui.checkbox(
                            &mut dialog.delete_data,
                            "Also delete my presets and saved files",
                        );
                    }
                    ui.label(
                        RichText::new(
                            "Your own presets, settings, drum kits, grooves and recorded audio \
                         that the plug-ins saved, in:",
                        )
                        .weak()
                        .small(),
                    );
                    for (dir, size) in &dialog.data {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}  ({})",
                                    dir.display(),
                                    human_size(*size)
                                ))
                                .monospace()
                                .small(),
                            );
                            if ui.small_button("Open").clicked() {
                                actions.push(UiAction::Open(dir.clone()));
                            }
                        });
                    }
                    if dialog.delete_data {
                        ui.label(
                        RichText::new(
                            "These files can't be recovered. Projects that use your own presets \
                             or recordings from these plug-ins may not load as they did. Copy \
                             anything you want to keep first.",
                        )
                        .color(ui.visuals().warn_fg_color),
                    );
                    } else if dialog.plugins {
                        ui.label(
                            RichText::new(
                                "Leave this off to keep them, for example when you're moving the \
                             plug-ins to another folder: they'll still be there after you \
                             install again.",
                            )
                            .weak()
                            .small(),
                        );
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let label = match (dialog.plugins, dialog.delete_data) {
                        (true, false) => "Uninstall",
                        (true, true) => "Uninstall and delete files",
                        (false, _) => "Delete files",
                    };
                    let can = dialog.plugins || !dialog.data.is_empty();
                    if ui.add_enabled(can, egui::Button::new(label)).clicked() {
                        actions.push(UiAction::RemoveConfirmed(Action::Uninstall {
                            id: dialog.id.clone(),
                            data: dialog.delete_data && !dialog.data.is_empty(),
                        }));
                    }
                    if ui.button("Cancel").clicked() {
                        actions.push(UiAction::RemoveCancelled);
                    }
                });
            });
        if modal.should_close() {
            actions.push(UiAction::RemoveCancelled);
        }
    }

    fn modals(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        self.install_dialog(ctx, actions);
        if self.install_confirm.is_some() {
            return;
        }
        self.setup_dialog(ctx, actions);
        self.remove_dialog(ctx, actions);
        let Some((action, running)) = self.confirm.clone() else {
            return;
        };
        let what = match &action {
            Action::Install(_) => "Install",
            Action::Uninstall { .. } => "Uninstall",
        };
        let pal = Palette::for_dark(ctx.theme() == egui::Theme::Dark);
        let modal = egui::Modal::new(egui::Id::unique("daw-confirm"))
            .frame(ui::modal_frame(&pal))
            .backdrop_color(ui::modal_backdrop(&pal))
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.heading(format!("{} running", join_running(&running)));
                ui.label(
                    "Plugins that are loaded in a DAW can't be replaced, and the DAW won't see new \
                 plugins until it rescans. Close the DAW first if you can.",
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("{what} anyway")).clicked() {
                        actions.push(UiAction::Confirmed(action.clone()));
                    }
                    if ui.button("Cancel").clicked() {
                        actions.push(UiAction::CancelConfirm);
                    }
                });
            });
        if modal.should_close() {
            actions.push(UiAction::CancelConfirm);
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
        let target = ui::fit_zoom(size * current);
        ((target - current).abs() > 0.005).then_some(target)
    } else {
        *last_maximized = Some(false);
        ((current - 1.0).abs() > 0.005).then_some(1.0)
    }
}

/// Things the UI asked for, applied after drawing (to keep borrows simple).
enum UiAction {
    Run(Action),
    InstallConfirmed(Action),
    InstallCancelled,
    SetTheme(ThemeMode),
    ConfirmRemove(String),
    Confirmed(Action),
    CancelConfirm,
    SelfUpdate,
    Open(PathBuf),
    ClearLog,
    DismissSettingsError,
    PickFolder(FolderKind),
    ResetFolder(FolderKind),
    CopyPath(FolderKind, PathBuf),
    RemoveConfirmed(Action),
    RemoveCancelled,
    SetupAccept,
    SetupOpenInstalled(PathBuf),
    SetupLater,
    SetupShow,
    SetupDismiss,
}

/// The offer to install this copy (Windows) or move it to Applications (macOS).
struct SetupDialog {
    offer: Offer,
    /// The dialog is showing; otherwise a banner offers to show it again.
    open: bool,
    /// Windows: also add a desktop shortcut.
    desktop: bool,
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
    delete_data: bool,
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
        let mut actions = Vec::new();
        let refresh = self.rack_ui(ui, &mut actions);
        self.modals(&ctx, &mut actions);

        if refresh {
            self.refresh(&ctx);
        }
        for a in actions {
            match a {
                UiAction::Run(action) => match action {
                    Action::Install(_) => {
                        self.install_confirm = Some(action);
                        ctx.request_repaint();
                    }
                    action => self.request(action, &ctx),
                },
                UiAction::InstallConfirmed(action) => {
                    self.install_confirm = None;
                    self.request(action, &ctx);
                }
                UiAction::InstallCancelled => {
                    self.install_confirm = None;
                    ctx.request_repaint();
                }
                UiAction::SetTheme(mode) => self.set_theme(&ctx, mode),
                UiAction::ConfirmRemove(id) => self.open_remove(id),
                UiAction::RemoveConfirmed(action) => {
                    self.remove = None;
                    self.request(action, &ctx);
                }
                UiAction::RemoveCancelled => self.remove = None,
                UiAction::Confirmed(action) => {
                    self.confirm = None;
                    self.run(action, &ctx);
                }
                UiAction::CancelConfirm => self.confirm = None,
                UiAction::SelfUpdate => self.apply_self_update(&ctx),
                UiAction::Open(path) => open_folder(&path),
                UiAction::ClearLog => self.log.clear(),
                UiAction::DismissSettingsError => self.settings_error = None,
                UiAction::PickFolder(kind) => {
                    self.pick_folder(kind, frame);
                    self.start_scan(&ctx);
                }
                UiAction::ResetFolder(kind) => {
                    self.reset_folder(kind);
                    self.start_scan(&ctx);
                }
                UiAction::SetupAccept => {
                    if let Some(dialog) = &self.setup {
                        let result = setup::accept(&dialog.offer, dialog.desktop);
                        self.relaunch(result);
                    }
                }
                UiAction::SetupOpenInstalled(exe) => self.relaunch(Ok(Relaunch::Exe(exe))),
                UiAction::SetupLater => {
                    if let Some(dialog) = &mut self.setup {
                        dialog.open = false;
                        dialog.error = None;
                    }
                }
                UiAction::SetupShow => {
                    if let Some(dialog) = &mut self.setup {
                        dialog.open = true;
                    }
                }
                UiAction::SetupDismiss => self.setup = None,
                UiAction::CopyPath(kind, path) => {
                    ctx.copy_text(path.display().to_string());
                    self.copied = Some((kind, Instant::now()));
                    // Redraw once the "Copied!" label should go back to "Copy path".
                    ctx.request_repaint_after(COPIED_FOR);
                }
            }
        }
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

fn banner(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(8.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(add);
        });
    ui.add_space(4.0);
}

/// A banner with a close button pinned to its right edge. Returns whether it was clicked.
fn banner_with_dismiss(ui: &mut egui::Ui, color: Color32, text: &str, pal: &Palette) -> bool {
    let mut dismissed = false;
    egui::Frame::new()
        .outer_margin(egui::Margin::symmetric(0, 4))
        .fill(color.gamma_multiply(0.18))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(8.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (_, close_clicked) = egui::containers::Sides::new()
                .height(36.0)
                .shrink_left()
                .wrap()
                .show(
                    ui,
                    |ui| {
                        ui.add(egui::Label::new(text).wrap());
                    },
                    |ui| ui::icon_button(ui, pal, Icon::Close, true, "Dismiss error").clicked(),
                );
            dismissed = close_clicked;
        });
    ui.add_space(4.0);
    dismissed
}

fn join_running(daws: &[String]) -> String {
    match daws {
        [one] => format!("{one} is"),
        many => format!("{} are", many.join(", ")),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn human_size(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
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
