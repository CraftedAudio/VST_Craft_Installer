//! The window. Network and disk work runs on background threads that report back through a
//! channel; the UI only reads results.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

use vst_craft_installer::catalog::{self, Catalog, Progress, SuiteStatus};
use vst_craft_installer::config::{APP_NAME, Config, VENDOR, VERSION};
use vst_craft_installer::daw;
use vst_craft_installer::github::Client;
use vst_craft_installer::logos;
use vst_craft_installer::manifest::Platform;
use vst_craft_installer::paths::{FolderKind, InstallDirs, state_dir, suite_data_dirs};
use vst_craft_installer::scan::{self, ScanResult};
use vst_craft_installer::selfupdate::{self, Relaunch, Update};
use vst_craft_installer::settings::{Settings, ThemeMode};
use vst_craft_installer::setup::{self, Offer};
use vst_craft_installer::state::InstalledState;

const DAW_POLL: Duration = Duration::from_secs(3);
/// How long "Copy path" shows "Copied!" after a click.
const COPIED_FOR: Duration = Duration::from_millis(1500);

/// Logo height in the suite list (points), and the decoded height (pixels) so it stays sharp on
/// high-DPI screens.
const LOGO_HEIGHT: f32 = 44.0;
const LOGO_PIXELS: u32 = 132;

/// Height of the VST_Craft banner at the top (points).
const HEADER_HEIGHT: f32 = 64.0;
/// Height of the Crafted Audio logo at the top right (points).
const BRAND_HEIGHT: f32 = 40.0;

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
    /// Only the newest scan may replace `scan`; slower, older scans are ignored.
    scan_generation: u64,
    scanning: bool,

    job: Option<Job>,
    /// Action waiting for "a DAW is running" confirmation.
    confirm: Option<(Action, Vec<String>)>,
    /// The "Remove <suite>" dialog, while open.
    remove: Option<RemoveDialog>,
    /// The offer to install this copy (Windows) or move it to Applications (macOS).
    setup: Option<SetupDialog>,
    log: Vec<(bool, String)>,
    /// Logo textures by (suite id, dark theme); `None` when the suite has no logo.
    logos: HashMap<(String, bool), Option<egui::TextureHandle>>,
    /// The VST_Craft banner: the app's own logo.
    vst_craft: Option<egui::TextureHandle>,
    /// The Crafted Audio logo (the company brand), for the light (`[0]`) and dark (`[1]`) theme.
    crafted_audio: [Option<egui::TextureHandle>; 2],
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
        configure_ui(&cc.egui_ctx);
        let config = Config::from_env();
        let client = Client::new(config.token.clone());
        let (tx, rx) = channel();
        let mut app = InstallerApp {
            standard_dirs: InstallDirs::standard().map_err(|e| format!("{e:#}")),
            state_dir: state_dir().map_err(|e| format!("{e:#}")),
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
            scan_generation: 0,
            scanning: false,
            job: None,
            confirm: None,
            remove: None,
            setup: setup::offer().map(|offer| SetupDialog {
                offer,
                open: true,
                desktop: true,
                error: None,
            }),
            log: Vec::new(),
            logos: HashMap::new(),
            vst_craft: logos::decode_vst_craft((HEADER_HEIGHT * 3.0) as u32)
                .map(|logo| texture(&cc.egui_ctx, "vst-craft", logo)),
            crafted_audio: [false, true].map(|dark| {
                let png = logos::crafted_audio_png(dark);
                let logo = logos::decode(png, (BRAND_HEIGHT * 3.0) as u32)?;
                let name = if dark {
                    "crafted-audio-dark"
                } else {
                    "crafted-audio-light"
                };
                Some(texture(&cc.egui_ctx, name, logo))
            }),
        };
        app.reload_state();
        if let Ok(dir) = &app.state_dir {
            match Settings::load_from(dir) {
                Ok(s) => app.settings = s,
                Err(e) => app.settings_error = Some(format!("{e:#}")),
            }
        }
        if let Some(theme) = app.settings.theme {
            cc.egui_ctx.set_theme(theme_preference(theme));
        }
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
        if let Ok(dir) = &self.state_dir {
            match self.settings.save_to(dir) {
                Ok(()) => self.settings_error = None,
                Err(e) => {
                    self.settings_error = Some(format!("Could not save the theme: {e:#}"));
                }
            }
        }
    }

    /// Shows a folder picker (with "New folder") for one of the install folders, and saves the
    /// choice.
    fn pick_folder(&mut self, kind: FolderKind, frame: &eframe::Frame) {
        let (Some(mut dirs), Ok(state_dir)) = (self.new_dirs(), self.state_dir.clone()) else {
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
        self.save_folders(dirs, &state_dir);
    }

    /// Sets one folder back to the standard one.
    fn reset_folder(&mut self, kind: FolderKind) {
        let (Some(mut dirs), Ok(standard), Ok(state_dir)) = (
            self.new_dirs(),
            self.standard_dirs.clone(),
            self.state_dir.clone(),
        ) else {
            return;
        };
        *dirs.get_mut(kind) = standard.get(kind).clone();
        self.save_folders(dirs, &state_dir);
    }

    fn save_folders(&mut self, dirs: InstallDirs, state_dir: &Path) {
        let standard = self.standard_dirs.as_ref().ok();
        // Stored only when it differs from the standard folders, so a later change to the
        // standard folders (e.g. a new installer version) still applies to everyone else.
        let settings = Settings {
            folders: (Some(&dirs) != standard).then_some(dirs),
            ..self.settings.clone()
        };
        match settings.save_to(state_dir) {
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

    /// Decodes and uploads the logos for the current theme the first time they're needed.
    fn load_logos(&mut self, ctx: &egui::Context, dark: bool) {
        let Some(catalog) = &self.catalog else { return };
        for suite in &catalog.manifest.suites {
            self.logos
                .entry((suite.id.clone(), dark))
                .or_insert_with(|| {
                    let logo = logos::decode(logos::png(&suite.id, dark)?, LOGO_PIXELS)?;
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [logo.width as usize, logo.height as usize],
                        &logo.rgba,
                    );
                    let name = format!("logo-{}-{}", suite.id, if dark { "dark" } else { "light" });
                    Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
                });
        }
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

    fn top_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) -> Option<bool> {
        let mut refresh = None;
        ui.horizontal(|ui| {
            // The app: VST_Craft banner + "Installer".
            match &self.vst_craft {
                Some(tex) => {
                    let size = tex.size_vec2() * (HEADER_HEIGHT / tex.size_vec2().y);
                    ui.add(egui::Image::from_texture((tex.id(), size)).fit_to_exact_size(size))
                        .on_hover_text(APP_NAME);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.label(RichText::new("Installer").strong().size(18.0));
                        ui.label(RichText::new(format!("v{VERSION}")).weak());
                    });
                }
                None => {
                    ui.heading(APP_NAME);
                    ui.label(RichText::new(format!("v{VERSION}")).weak());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The company: Crafted Audio, top right.
                if let Some(tex) = &self.crafted_audio[ui.visuals().dark_mode as usize] {
                    let size = tex.size_vec2() * (BRAND_HEIGHT / tex.size_vec2().y);
                    ui.add(
                        egui::Image::from_texture((tex.id(), size))
                            .fit_to_exact_size(size)
                            .corner_radius(6),
                    )
                    .on_hover_text(format!("{APP_NAME} is made by {VENDOR}"));
                    ui.add_space(8.0);
                }
                let enabled = !self.loading && self.job.is_none();
                if ui
                    .add_enabled(enabled, egui::Button::new("Check for updates"))
                    .clicked()
                {
                    refresh = Some(true);
                }
                if self.loading || self.scanning {
                    ui.spinner();
                }
                let dark = ui.visuals().dark_mode;
                // Right-to-left layout: the moon is added first, so the sun ends up to its left.
                if ui
                    .add(egui::Button::new("🌙").selected(dark))
                    .on_hover_text("Dark theme")
                    .clicked()
                    && !dark
                {
                    actions.push(UiAction::SetTheme(ThemeMode::Dark));
                }
                if ui
                    .add(egui::Button::new("☀️").selected(!dark))
                    .on_hover_text("Light theme")
                    .clicked()
                    && dark
                {
                    actions.push(UiAction::SetTheme(ThemeMode::Light));
                }
            });
        });
        refresh
    }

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
            banner(ui, danger, |ui| {
                ui.label(e);
            });
        }
    }

    fn summary(&self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) {
        let Some(catalog) = &self.catalog else { return };
        let m = &catalog.manifest;
        let date = m.date.split('T').next().unwrap_or(&m.date);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Latest release: {} ({date})", m.tag)).strong());
        });

        let mut updates = Vec::new();
        let mut new = Vec::new();
        for s in &m.suites {
            match self.status_of(&s.id) {
                Some(st) if st.wants_install() => updates.push(s.id.clone()),
                Some(SuiteStatus::NotInstalled) => new.push(s.id.clone()),
                _ => {}
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(match (updates.len(), new.len()) {
                (0, 0) => "Everything is up to date.".to_owned(),
                (u, 0) => plural(u, "suite to update", "suites to update"),
                (0, n) => plural(n, "new suite", "new suites"),
                (u, n) => format!(
                    "{} · {}",
                    plural(u, "suite to update", "suites to update"),
                    plural(n, "new suite", "new suites")
                ),
            });
            let idle = self.job.is_none();
            if !updates.is_empty() && ui.add_enabled(idle, primary_button("Update all")).clicked() {
                actions.push(UiAction::Run(Action::Install(updates.clone())));
            }
            if !new.is_empty()
                && ui
                    .add_enabled(idle, primary_button("Install all new"))
                    .clicked()
            {
                actions.push(UiAction::Run(Action::Install(new.clone())));
            }
        });
    }

    fn suite_list(&self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) {
        let Some(catalog) = &self.catalog else {
            if self.loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the latest release…");
                });
            }
            return;
        };
        let platform = Platform::current();
        let idle = self.job.is_none();
        let new_dirs = self.new_dirs();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for suite in &catalog.manifest.suites {
                    let Some(status) = self.status_of(&suite.id) else {
                        continue;
                    };
                    card_frame(ui).show(ui, |ui| {
                        // Suite entries use one half-point less than the rest of the window.
                        shrink_suite_entry_fonts(ui);
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let logo = self.logos.get(&(suite.id.clone(), ui.visuals().dark_mode));
                            match logo.and_then(Option::as_ref) {
                                Some(tex) => {
                                    let size = tex.size_vec2() * (LOGO_HEIGHT / tex.size_vec2().y);
                                    ui.add(
                                        egui::Image::from_texture((tex.id(), size))
                                            .fit_to_exact_size(size)
                                            .corner_radius(4.0),
                                    )
                                    .on_hover_text(&suite.name);
                                }
                                None => {
                                    ui.label(RichText::new(&suite.name).strong().size(15.5));
                                }
                            }
                            let status_response = ui.label(
                                RichText::new(status.label()).color(status_color(&status, ui)),
                            );
                            if status == SuiteStatus::FoundOnDisk {
                                let found = self.scan.for_suite(&suite.id);
                                if !found.is_empty() {
                                    let mut tip = String::from("Found in:");
                                    for plugin in found {
                                        tip.push('\n');
                                        tip.push_str(&plugin.path.display().to_string());
                                    }
                                    status_response.on_hover_text(tip);
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    // Primary action first: in a right-to-left layout it ends up
                                    // at the right edge, with Uninstall immediately to its left.
                                    if status.can_install() {
                                        let label = match status {
                                            SuiteStatus::NotInstalled => "Install",
                                            SuiteStatus::UpdateAvailable { .. } => "Update",
                                            SuiteStatus::UpToDate { .. } => "Reinstall",
                                            _ => "Install",
                                        };
                                        let primary = status.wants_install()
                                            || matches!(status, SuiteStatus::NotInstalled);
                                        let button = if primary {
                                            primary_button(label)
                                        } else {
                                            egui::Button::new(label)
                                        };
                                        if ui.add_enabled(idle, button).clicked() {
                                            actions.push(UiAction::Run(Action::Install(vec![
                                                suite.id.clone(),
                                            ])));
                                        }
                                    }
                                    let has_saved_files =
                                        suite_data_dirs(&suite.name).iter().any(|dir| dir.exists());
                                    let can_uninstall = self.can_uninstall(&suite.id);
                                    if ui
                                        .add_enabled(
                                            idle && can_uninstall,
                                            egui::Button::new("Uninstall"),
                                        )
                                        .on_hover_text(
                                            "Uninstall the plug-ins, and optionally your saved \
                                             presets and files",
                                        )
                                        .clicked()
                                    {
                                        actions.push(UiAction::ConfirmRemove(suite.id.clone()));
                                    }
                                    // Saved files can outlive the plug-ins. Keep a separate way
                                    // to clean them up without enabling Uninstall for a suite
                                    // that isn't installed.
                                    if !can_uninstall
                                        && has_saved_files
                                        && ui
                                            .add_enabled(idle, egui::Button::new("Saved files…"))
                                            .on_hover_text(
                                                "Delete presets, settings and other files the \
                                                 plug-ins saved",
                                            )
                                            .clicked()
                                    {
                                        actions.push(UiAction::ConfirmRemove(suite.id.clone()));
                                    }
                                    if let Some(inst) = self.installed.suites.get(&suite.id)
                                        && let Some(new_dirs) = &new_dirs
                                    {
                                        let guides =
                                            inst.dirs_or(new_dirs).guides.join(&suite.name);
                                        if guides.is_dir() && ui.button("User guides").clicked() {
                                            actions.push(UiAction::Open(guides));
                                        }
                                    }
                                },
                            );
                        });
                        if !suite.description.is_empty() {
                            ui.label(&suite.description);
                        }
                        // Installed somewhere other than the folders for new installs: say where,
                        // since updates go there.
                        if let Some(inst_dirs) = self
                            .installed
                            .suites
                            .get(&suite.id)
                            .and_then(|i| i.dirs.as_ref())
                            && new_dirs.as_ref() != Some(inst_dirs)
                        {
                            ui.label(
                                RichText::new(format!(
                                    "Installed in {} and {} (updates go there)",
                                    inst_dirs.vst3.display(),
                                    inst_dirs.clap.display()
                                ))
                                .weak()
                                .small(),
                            );
                        }
                        let plugins: Vec<&str> = suite
                            .plugins_for(platform)
                            .map(|p| p.name.as_str())
                            .collect();
                        let size = suite
                            .download_for(platform)
                            .map(|d| format!(" · {} download", human_size(d.size)))
                            .unwrap_or_default();
                        ui.collapsing(
                            RichText::new(format!(
                                "{}{size}",
                                plural(plugins.len(), "plugin", "plugins")
                            ))
                            .weak(),
                            |ui| {
                                let mut series: Option<&str> = None;
                                for p in suite.plugins_for(platform) {
                                    if p.series.as_deref() != series {
                                        series = p.series.as_deref();
                                        if let Some(s) = series {
                                            ui.label(RichText::new(s).strong());
                                        }
                                    }
                                    ui.label(format!(
                                        "  {}  ({})",
                                        p.name,
                                        p.formats.join(", ").to_uppercase()
                                    ));
                                }
                            },
                        );
                    });
                    ui.add_space(4.0);
                }
            });
    }

    fn bottom(&mut self, ui: &mut egui::Ui, actions: &mut Vec<UiAction>) {
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(&job.title).strong());
                ui.label(&job.step);
                if ui.button("Cancel").clicked() {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            });
            if let Some((done, total)) = job.downloaded {
                let frac = if total > 0 {
                    done as f32 / total as f32
                } else {
                    0.0
                };
                ui.add(egui::ProgressBar::new(frac).text(format!(
                    "{} / {}",
                    human_size(done),
                    human_size(total)
                )));
            }
        }
        if !self.log.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Activity").weak());
                if ui.small_button("Clear").clicked() {
                    actions.push(UiAction::ClearLog);
                }
            });
            egui::ScrollArea::vertical()
                .max_height(90.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (ok, line) in &self.log {
                        let color = if *ok {
                            ui.visuals().text_color()
                        } else {
                            ui.visuals().error_fg_color
                        };
                        ui.label(RichText::new(line).color(color));
                    }
                });
        }
        if let (Some(dirs), Ok(standard)) = (self.new_dirs(), &self.standard_dirs) {
            let idle = self.job.is_none();
            egui::CollapsingHeader::new(RichText::new("Install folders").strong())
                .id_salt("install-folders")
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "New installs go to these folders. Installed suites are updated \
                             where they already are.",
                        )
                        .weak()
                        .small(),
                    );
                    egui::Grid::new("folders")
                        .num_columns(3)
                        .spacing([8.0, 2.0])
                        .show(ui, |ui| {
                            for kind in FolderKind::ALL {
                                let dir = dirs.get(kind);
                                let is_standard = dir == standard.get(kind);
                                ui.label(kind.label());
                                ui.label(RichText::new(dir.display().to_string()).monospace())
                                    .on_hover_text(if is_standard {
                                        "The standard folder"
                                    } else {
                                        "Your folder"
                                    });
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(idle, egui::Button::new("Change…").small())
                                        .on_hover_text("Pick another folder, or make a new one")
                                        .clicked()
                                    {
                                        actions.push(UiAction::PickFolder(kind));
                                    }
                                    if dir.is_dir() && ui.small_button("Open").clicked() {
                                        actions.push(UiAction::Open(dir.clone()));
                                    }
                                    let just_copied = self.copied.is_some_and(|(k, at)| {
                                        k == kind && at.elapsed() < COPIED_FOR
                                    });
                                    let label = if just_copied { "Copied!" } else { "Copy path" };
                                    if ui
                                        .small_button(label)
                                        .on_hover_text(
                                            "Copy this folder's path, to paste into your DAW's \
                                             plug-in folder settings",
                                        )
                                        .clicked()
                                    {
                                        actions.push(UiAction::CopyPath(kind, dir.clone()));
                                    }
                                    if !is_standard
                                        && ui
                                            .add_enabled(
                                                idle,
                                                egui::Button::new("Use default").small(),
                                            )
                                            .on_hover_text(standard.get(kind).display().to_string())
                                            .clicked()
                                    {
                                        actions.push(UiAction::ResetFolder(kind));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    // Most DAWs only look in the standard plug-in folders, so a custom one needs
                    // adding to the DAW; stress it when one is in use.
                    let custom_plugins = [FolderKind::Vst3, FolderKind::Clap]
                        .iter()
                        .any(|&k| dirs.get(k) != standard.get(k));
                    if custom_plugins {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(
                                "You're using your own plug-in folder. Your DAW won't find these \
                                 plug-ins until you add the folder to its plug-in locations \
                                 (usually under Preferences or Plug-in Manager), using \"Copy path\" \
                                 above, then rescan.",
                            )
                            .small()
                            .color(ui.visuals().warn_fg_color),
                        );
                    }
                    // Pro Tools loads only AAX, so point its users to a free VST3 host plugin.
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(
                            RichText::new(
                                "Pro Tools loads only AAX plug-ins. To use these plug-ins there, \
                                 load their VST3 versions inside a free host plug-in such as ",
                            )
                            .small()
                            .weak(),
                        );
                        ui.hyperlink_to(
                            RichText::new("Plugin Buddy").small(),
                            "https://www.modalics.com/products/plugin-buddy-free",
                        );
                        ui.label(RichText::new(" (AAX, Windows and macOS).").small().weak());
                    });
                });
        }
        if let Some(e) = &self.self_update_error {
            ui.label(
                RichText::new(format!("Installer update check: {e}"))
                    .weak()
                    .small(),
            );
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
        let modal = egui::Modal::new(egui::Id::unique("setup-offer")).show(ctx, |ui| {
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
        let modal = egui::Modal::new(egui::Id::unique("remove-suite")).show(ctx, |ui| {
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
                ui.label(RichText::new(format!("No saved files were found for {name}.")).weak());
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
                            RichText::new(format!("{}  ({})", dir.display(), human_size(*size)))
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
        self.setup_dialog(ctx, actions);
        self.remove_dialog(ctx, actions);
        let Some((action, running)) = self.confirm.clone() else {
            return;
        };
        let what = match &action {
            Action::Install(_) => "Install",
            Action::Uninstall { .. } => "Uninstall",
        };
        let modal = egui::Modal::new(egui::Id::unique("daw-confirm")).show(ctx, |ui| {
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

/// Things the UI asked for, applied after drawing (to keep borrows simple).
enum UiAction {
    Run(Action),
    SetTheme(ThemeMode),
    ConfirmRemove(String),
    Confirmed(Action),
    CancelConfirm,
    SelfUpdate,
    Open(PathBuf),
    ClearLog,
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
        self.handle_messages(ctx);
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
        self.load_logos(&ctx, ui.visuals().dark_mode);
        let mut refresh = None;

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(6.0);
            refresh = self.top_bar(ui, &mut actions);
            self.banners(ui, &mut actions);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.add_space(4.0);
            self.bottom(ui, &mut actions);
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            self.summary(ui, &mut actions);
            ui.separator();
            self.suite_list(ui, &mut actions);
        });
        self.modals(&ctx, &mut actions);

        if refresh.is_some() {
            self.refresh(&ctx);
        }
        for a in actions {
            match a {
                UiAction::Run(action) => self.request(action, &ctx),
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

/// Installs the bundled UI typeface and the app's compact, theme-aware visual style.
fn configure_ui(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut inter =
        egui::FontData::from_static(include_bytes!("../assets/fonts/InterVariable.ttf"));
    // Inter is a variable font in 0.37's rasterizer. A slightly heavier body weight reads better
    // at small sizes than the default 400, while optical size 14 is tuned for UI text.
    inter.tweak.coords =
        egui::epaint::text::VariationCoords::new([(b"wght", 460.0), (b"opsz", 14.0)]);
    fonts.font_data.insert("Inter".to_owned(), Arc::new(inter));
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".to_owned());
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 26.0;

        let visuals = &mut style.visuals;
        let radius = egui::CornerRadius::same(6);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = radius;
        }
        visuals.window_corner_radius = egui::CornerRadius::same(10);
        visuals.menu_corner_radius = egui::CornerRadius::same(8);

        let rgb = Color32::from_rgb;
        if visuals.dark_mode {
            visuals.panel_fill = rgb(21, 23, 28);
            visuals.window_fill = rgb(28, 31, 38);
            visuals.extreme_bg_color = rgb(15, 17, 21);
            visuals.faint_bg_color = rgb(28, 31, 38);
            visuals.window_stroke = egui::Stroke::new(1.0, rgb(51, 57, 68));
            visuals.widgets.noninteractive.bg_fill = visuals.panel_fill;
            visuals.widgets.noninteractive.weak_bg_fill = visuals.panel_fill;
            visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, rgb(49, 55, 66));
            visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, rgb(226, 229, 235));
            visuals.widgets.inactive.weak_bg_fill = rgb(39, 43, 52);
            visuals.widgets.inactive.bg_fill = rgb(49, 54, 65);
            visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, rgb(226, 229, 235));
            visuals.widgets.hovered.weak_bg_fill = rgb(49, 54, 65);
            visuals.widgets.hovered.bg_fill = rgb(59, 66, 80);
            visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, rgb(82, 91, 108));
            visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5, rgb(248, 249, 251));
            visuals.widgets.active.weak_bg_fill = rgb(59, 66, 80);
            visuals.widgets.active.bg_fill = rgb(68, 76, 92);
            visuals.widgets.active.fg_stroke = egui::Stroke::new(2.0, Color32::WHITE);
            visuals.widgets.open.weak_bg_fill = rgb(39, 43, 52);
            visuals.widgets.open.bg_fill = rgb(21, 23, 28);
            visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, rgb(226, 229, 235));
            visuals.weak_text_color = Some(rgb(154, 161, 174));
            visuals.hyperlink_color = rgb(112, 168, 255);
            visuals.warn_fg_color = rgb(231, 176, 75);
            visuals.error_fg_color = rgb(240, 122, 122);
            visuals.selection.bg_fill = rgb(45, 95, 192);
            visuals.selection.stroke = egui::Stroke::new(1.0, Color32::WHITE);
        } else {
            visuals.panel_fill = rgb(243, 245, 248);
            visuals.window_fill = rgb(255, 255, 255);
            visuals.extreme_bg_color = rgb(250, 251, 253);
            visuals.faint_bg_color = rgb(255, 255, 255);
            visuals.window_stroke = egui::Stroke::new(1.0, rgb(210, 216, 225));
            visuals.widgets.noninteractive.bg_fill = visuals.panel_fill;
            visuals.widgets.noninteractive.weak_bg_fill = visuals.panel_fill;
            visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, rgb(213, 218, 226));
            visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, rgb(30, 35, 43));
            visuals.widgets.inactive.weak_bg_fill = rgb(235, 238, 243);
            visuals.widgets.inactive.bg_fill = rgb(223, 228, 236);
            visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, rgb(30, 35, 43));
            visuals.widgets.hovered.weak_bg_fill = rgb(224, 229, 237);
            visuals.widgets.hovered.bg_fill = rgb(213, 220, 231);
            visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, rgb(152, 163, 180));
            visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5, rgb(16, 20, 26));
            visuals.widgets.active.weak_bg_fill = rgb(206, 214, 226);
            visuals.widgets.active.bg_fill = rgb(196, 206, 221);
            visuals.widgets.active.fg_stroke = egui::Stroke::new(2.0, rgb(10, 13, 18));
            visuals.widgets.open.weak_bg_fill = rgb(235, 238, 243);
            visuals.widgets.open.bg_fill = rgb(255, 255, 255);
            visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, rgb(30, 35, 43));
            visuals.weak_text_color = Some(rgb(92, 101, 114));
            visuals.hyperlink_color = rgb(29, 97, 206);
            visuals.warn_fg_color = rgb(154, 90, 0);
            visuals.error_fg_color = rgb(179, 48, 48);
            visuals.selection.bg_fill = rgb(42, 112, 226);
            visuals.selection.stroke = egui::Stroke::new(1.0, Color32::WHITE);
        }
    });
}

/// Makes text inside a suite card half a point smaller than the window's base styles.
fn shrink_suite_entry_fonts(ui: &mut egui::Ui) {
    let text_styles = &mut ui.style_mut().text_styles;
    for text_style in [
        egui::TextStyle::Body,
        egui::TextStyle::Button,
        egui::TextStyle::Small,
    ] {
        if let Some(font) = text_styles.get_mut(&text_style) {
            font.size = (font.size - 0.5).max(1.0);
        }
    }
}

fn card_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(
            1.0,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .corner_radius(10.0)
        .inner_margin(12.0)
}

fn theme_preference(mode: ThemeMode) -> egui::ThemePreference {
    match mode {
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::Dark => egui::ThemePreference::Dark,
    }
}

/// The one high-emphasis action per row (install/update). White on `#2563EB` passes WCAG AA
/// contrast in both themes.
fn primary_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label.to_owned())
            .strong()
            .color(Color32::WHITE),
    )
    .fill(Color32::from_rgb(37, 99, 235))
    .stroke(egui::Stroke::NONE)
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

fn status_color(status: &SuiteStatus, ui: &egui::Ui) -> Color32 {
    let dark = ui.visuals().dark_mode;
    match status {
        SuiteStatus::UpToDate { .. } => {
            if dark {
                Color32::from_rgb(99, 199, 122)
            } else {
                Color32::from_rgb(28, 116, 56)
            }
        }
        SuiteStatus::UpdateAvailable { .. }
        | SuiteStatus::Missing { .. }
        | SuiteStatus::FoundOnDisk => ui.visuals().warn_fg_color,
        SuiteStatus::NotInstalled => ui.visuals().hyperlink_color,
        SuiteStatus::Unavailable => ui.visuals().weak_text_color(),
    }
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
