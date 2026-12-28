//! Resolve installer state into the view data the upstream interface crate paints.

use vn_installer_ui::{
    ActionButton, BannerActionStyle, BannerActionView, BannerTone, BannerView, ButtonKind,
    CatalogView, DawOverlay, FolderRow, FolderSlot, FoldersView, Icon, InstallOverlay,
    InstallSuiteRow, InstallerView, JobView, LogLine, OverlayView, PluginView, PreviewView,
    RemoveDataView, RemoveOverlay, SetupOverlay, SidebarView, StatusTone, StatusView, SuiteView,
};

use super::*;

impl InstallerApp {
    /// Build one immutable frame of display data from the installer's current state.
    pub(super) fn installer_view(&self, ctx: &egui::Context) -> InstallerView {
        let dark = ctx.theme() == egui::Theme::Dark;
        let catalog = self.catalog_view();
        let sidebar = self.sidebar_view(catalog.as_ref());
        InstallerView {
            version: VERSION.to_owned(),
            app_icon: self.app_icon.clone(),
            company_logo: self.crafted_audio[usize::from(dark)].clone(),
            catalog,
            sidebar,
            loading: self.loading,
            scanning: self.scanning,
            job: self.job.as_ref().map(|job| JobView {
                title: job.title.clone(),
                step: job.step.clone(),
                downloaded: job.downloaded,
            }),
            log: self
                .log
                .iter()
                .map(|(ok, text)| LogLine {
                    ok: *ok,
                    text: text.clone(),
                })
                .collect(),
            self_update_error: self.self_update_error.clone(),
            banners: self.banners_view(),
            folders: self.folders_view(),
            previews: self.previews_view(),
            overlays: self.overlays_view(ctx),
        }
    }

    pub(super) fn catalog_view(&self) -> Option<CatalogView> {
        let catalog = self.catalog.as_ref()?;
        Some(CatalogView {
            tag: catalog.manifest.tag.clone(),
            released: pretty_date(&catalog.manifest.date),
            today: today(),
            suites: catalog
                .manifest
                .suites
                .iter()
                .map(|suite| self.suite_view(suite))
                .collect(),
        })
    }

    fn suite_view(&self, suite: &Suite) -> SuiteView {
        let status = self
            .status_of(&suite.id)
            .unwrap_or(SuiteStatus::Unavailable);
        let (short, tone) = short_status(&status);
        let platform = Platform::current();
        SuiteView {
            id: suite.id.clone(),
            name: suite.name.clone(),
            description: suite.description.clone(),
            plugins: suite
                .plugins_for(platform)
                .map(|plugin| self.plugin_view(suite, plugin))
                .collect(),
            default_plugin: plugin_info::default_plugin(&suite.id).map(str::to_owned),
            facts: suite_facts(suite),
            status: StatusView {
                short: short.to_owned(),
                label: status.label().to_owned(),
                tone,
            },
            actions: self.suite_actions(suite, &status),
            emblem_light: self
                .emblems
                .get(&(suite.id.clone(), false))
                .and_then(Clone::clone),
            emblem_dark: self
                .emblems
                .get(&(suite.id.clone(), true))
                .and_then(Clone::clone),
        }
    }

    fn plugin_view(&self, suite: &Suite, plugin: &Plugin) -> PluginView {
        let info = plugin_info::lookup(&suite.id, &plugin.name);
        PluginView {
            name: plugin.name.clone(),
            series: plugin.series.clone(),
            role: info.map(|info| info.role.clone()).unwrap_or_default(),
            description: info
                .map(|info| info.description.clone())
                .unwrap_or_default(),
            preview: info.map(|info| info.preview.clone()),
            specs: plugin_specs(suite, plugin),
        }
    }

    fn suite_actions(&self, suite: &Suite, status: &SuiteStatus) -> Vec<ActionButton> {
        let idle = self.job.is_none();
        let can_uninstall = self.can_uninstall(&suite.id);
        let has_saved_files = suite_data_dirs(&suite.name).iter().any(|dir| dir.exists());
        let mut buttons = Vec::new();
        if !can_uninstall && has_saved_files && !matches!(status, SuiteStatus::Unavailable) {
            buttons.push(ActionButton {
                label: "Saved files…".to_owned(),
                icon: None,
                kind: ButtonKind::Ghost,
                enabled: idle,
                intent: Intent::RequestRemove {
                    suite: suite.id.clone(),
                },
            });
        }
        if let Some(inst) = self.installed.suites.get(&suite.id)
            && let Some(new_dirs) = self.new_dirs()
        {
            let guides = inst.dirs_or(&new_dirs).guides.join(&suite.name);
            if guides.is_dir() {
                buttons.push(ActionButton {
                    label: "User guides".to_owned(),
                    icon: Some(Icon::Guides),
                    kind: ButtonKind::Quiet,
                    enabled: idle,
                    intent: Intent::OpenUserGuides {
                        suite: suite.id.clone(),
                    },
                });
            }
        }
        if status.can_install() {
            let label = match status {
                SuiteStatus::NotInstalled => "Install suite",
                SuiteStatus::UpdateAvailable { .. } => "Update suite",
                SuiteStatus::UpToDate { .. } => "Reinstall suite",
                SuiteStatus::Missing { .. } | SuiteStatus::FoundOnDisk => "Install suite",
                SuiteStatus::Unavailable => "Install suite",
            };
            let primary = matches!(
                status,
                SuiteStatus::NotInstalled | SuiteStatus::UpdateAvailable { .. }
            );
            buttons.push(ActionButton {
                label: label.to_owned(),
                icon: Some(Icon::Download),
                kind: if primary {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Quiet
                },
                enabled: idle,
                intent: Intent::RequestInstall {
                    suites: vec![suite.id.clone()],
                },
            });
        }
        buttons.push(ActionButton {
            label: "Uninstall".to_owned(),
            icon: Some(Icon::Trash),
            kind: ButtonKind::Quiet,
            enabled: idle && can_uninstall,
            intent: Intent::RequestRemove {
                suite: suite.id.clone(),
            },
        });
        buttons
    }

    fn pending_installs(&self) -> (Vec<String>, Vec<String>) {
        let mut updates = Vec::new();
        let mut new = Vec::new();
        if let Some(catalog) = &self.catalog {
            for suite in &catalog.manifest.suites {
                match self.status_of(&suite.id) {
                    Some(status) if status.wants_install() => updates.push(suite.id.clone()),
                    Some(SuiteStatus::NotInstalled) => new.push(suite.id.clone()),
                    _ => {}
                }
            }
        }
        (updates, new)
    }

    fn sidebar_view(&self, catalog: Option<&CatalogView>) -> SidebarView {
        let (updates, new) = self.pending_installs();
        let summary = if catalog.is_none() {
            if self.loading {
                "Reading the latest release…".to_owned()
            } else {
                "No release loaded yet.".to_owned()
            }
        } else {
            let mut pieces = Vec::new();
            if !new.is_empty() {
                pieces.push(format!(
                    "{} from {}",
                    plural(new.len(), "new suite", "new suites"),
                    self.catalog
                        .as_ref()
                        .map(|catalog| catalog.manifest.tag.as_str())
                        .unwrap_or("")
                ));
            }
            if !updates.is_empty() {
                pieces.push(plural(
                    updates.len(),
                    "update available",
                    "updates available",
                ));
            }
            if pieces.is_empty() {
                "Everything is up to date.".to_owned()
            } else {
                format!("{}.", pieces.join(" · "))
            }
        };
        let idle = self.job.is_none();
        let update_all = (!updates.is_empty()).then(|| ActionButton {
            label: "Update all".to_owned(),
            icon: Some(Icon::Refresh),
            kind: ButtonKind::Primary,
            enabled: idle,
            intent: Intent::RequestInstall { suites: updates },
        });
        let install_new = (!new.is_empty()).then(|| ActionButton {
            label: "Install all new".to_owned(),
            icon: Some(Icon::Download),
            kind: if update_all.is_some() {
                ButtonKind::Quiet
            } else {
                ButtonKind::Primary
            },
            enabled: idle,
            intent: Intent::RequestInstall { suites: new },
        });
        SidebarView {
            summary,
            update_all,
            install_new,
        }
    }

    fn banners_view(&self) -> Vec<BannerView> {
        let mut banners = Vec::new();
        let action = |label: &str, style: BannerActionStyle, enabled: bool, intent: Intent| {
            BannerActionView {
                label: label.to_owned(),
                style,
                enabled,
                intent,
            }
        };
        if let Some(dialog) = self.setup.as_ref().filter(|dialog| !dialog.open) {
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
            banners.push(BannerView {
                tone: BannerTone::Info,
                text,
                actions: vec![
                    action(button, BannerActionStyle::Button, true, Intent::SetupShow),
                    action(
                        "Dismiss",
                        BannerActionStyle::Small,
                        true,
                        Intent::SetupDismiss,
                    ),
                ],
            });
        }
        if let Some(update) = &self.self_update {
            let mut actions = vec![action(
                "Update installer",
                BannerActionStyle::Button,
                self.job.is_none(),
                Intent::SelfUpdate,
            )];
            if !update.release_url.is_empty() {
                actions.push(action(
                    "Release notes",
                    BannerActionStyle::Link,
                    true,
                    Intent::OpenUrl {
                        url: update.release_url.clone(),
                    },
                ));
            }
            banners.push(BannerView {
                tone: BannerTone::Info,
                text: format!("Installer v{} is available.", update.version),
                actions,
            });
        }
        if !self.daws.is_empty() {
            banners.push(BannerView {
                tone: BannerTone::Warning,
                text: format!(
                    "{} running. Close it before installing so plugin files aren't in use, \
                     then rescan plugins when you reopen it.",
                    join_running(&self.daws)
                ),
                actions: Vec::new(),
            });
        }
        if self.config.token.is_some() {
            banners.push(BannerView {
                tone: BannerTone::Note,
                text: "Using the access token from VST_CRAFT_TOKEN / GITHUB_TOKEN.".to_owned(),
                actions: Vec::new(),
            });
        }
        for error in [&self.load_error, &self.state_error].into_iter().flatten() {
            banners.push(BannerView {
                tone: BannerTone::Error,
                text: error.clone(),
                actions: Vec::new(),
            });
        }
        if let Err(error) = &self.standard_dirs {
            banners.push(BannerView {
                tone: BannerTone::Error,
                text: format!("No install folders: {error}"),
                actions: Vec::new(),
            });
        }
        if let Some(error) = &self.settings_error {
            banners.push(BannerView {
                tone: BannerTone::Error,
                text: error.clone(),
                actions: vec![action(
                    "Dismiss error",
                    BannerActionStyle::Close,
                    true,
                    Intent::DismissSettingsError,
                )],
            });
        }
        banners
    }

    fn folders_view(&self) -> Option<FoldersView> {
        let dirs = self.new_dirs()?;
        let standard = self.standard_dirs.as_ref().ok()?;
        let rows = FolderSlot::ALL
            .into_iter()
            .map(|slot| {
                let kind = folder_kind(slot);
                let dir = dirs.get(kind);
                let standard_dir = standard.get(kind);
                FolderRow {
                    slot,
                    path: dir.display().to_string(),
                    standard: standard_dir.display().to_string(),
                    is_standard: dir == standard_dir,
                    exists: dir.is_dir(),
                    just_copied: self
                        .copied
                        .as_ref()
                        .is_some_and(|(copied, at)| *copied == kind && at.elapsed() < COPIED_FOR),
                }
            })
            .collect();
        Some(FoldersView {
            rows,
            custom_plugins: dirs.vst3 != standard.vst3 || dirs.clap != standard.clap,
        })
    }

    fn previews_view(&self) -> Vec<PreviewView> {
        vst_craft_installer::plugin_previews::PREVIEWS
            .iter()
            .filter_map(|(name, _)| {
                let texture = self.previews.texture(name).cloned();
                let error = self.previews.error(name).map(str::to_owned);
                (texture.is_some() || error.is_some()).then(|| PreviewView {
                    name: (*name).to_owned(),
                    texture,
                    error,
                })
            })
            .collect()
    }

    fn overlays_view(&self, ctx: &egui::Context) -> Vec<OverlayView> {
        if let Some(install) = self.install_overlay(ctx) {
            return vec![OverlayView::Install(install)];
        }
        let mut overlays = Vec::new();
        if let Some(setup) = self.setup_overlay() {
            overlays.push(OverlayView::Setup(setup));
        }
        if let Some(remove) = &self.remove {
            overlays.push(OverlayView::Remove(RemoveOverlay {
                key: remove.id.clone(),
                name: remove.name.clone(),
                plugins: remove.plugins,
                data: remove
                    .data
                    .iter()
                    .map(|(path, size)| RemoveDataView {
                        path: path.display().to_string(),
                        size: *size,
                    })
                    .collect(),
            }));
        }
        if let Some((action, running)) = &self.confirm {
            let what = match action {
                Action::Install(_) => "Install",
                Action::Uninstall { .. } => "Uninstall",
            };
            overlays.push(OverlayView::Daw(DawOverlay {
                title: format!("{} running", join_running(running)),
                confirm_label: format!("{what} anyway"),
            }));
        }
        overlays
    }

    fn install_overlay(&self, ctx: &egui::Context) -> Option<InstallOverlay> {
        let action = self.install_confirm.as_ref()?;
        let Action::Install(ids) = action else {
            return None;
        };
        let catalog = self.catalog.as_ref()?;
        let suites: Vec<&Suite> = ids.iter().filter_map(|id| catalog.suite(id)).collect();
        if suites.is_empty() || suites.len() != ids.len() {
            return None;
        }
        let statuses: Vec<SuiteStatus> = suites
            .iter()
            .map(|suite| {
                self.status_of(&suite.id)
                    .unwrap_or(SuiteStatus::Unavailable)
            })
            .collect();
        let verb = install_verb(&statuses);
        let platform = Platform::current();
        let mut plugin_count = 0usize;
        let mut guide_count = 0usize;
        let mut download_size = 0u64;
        let mut formats: Vec<String> = Vec::new();
        for suite in &suites {
            plugin_count += suite.plugins_for(platform).count();
            guide_count += suite.guides.len();
            download_size += suite.download_for(platform).map_or(0, |file| file.size);
            formats.extend(
                suite
                    .plugins_for(platform)
                    .flat_map(|plugin| plugin.formats.iter())
                    .map(|format| format.to_uppercase()),
            );
        }
        formats.sort_by_key(|format| match format.as_str() {
            "VST3" => 0,
            "CLAP" => 1,
            _ => 2,
        });
        formats.dedup();
        let mut facts = vec![plural(plugin_count, "plug-in", "plug-ins")];
        if !formats.is_empty() {
            facts.push(formats.join(" + "));
        }
        if guide_count > 0 {
            facts.push(plural(guide_count, "PDF guide", "PDF guides"));
        }
        if download_size > 0 {
            facts.push(format!("{} download", human_size(download_size)));
        }
        let who = if suites.len() == 1 {
            suites[0].name.clone()
        } else {
            format!("{} suites", suites.len())
        };
        let tag = &catalog.manifest.tag;
        let platform_label = platform.label();
        let description = match verb {
            InstallVerb::Install => format!("This installs {who} from {tag} for {platform_label}."),
            InstallVerb::Update => format!(
                "This updates {who} to {tag} for {platform_label}. Existing plug-ins are replaced; \
                 your presets and saved files stay."
            ),
            InstallVerb::Reinstall => format!(
                "This reinstalls {who} from {tag} for {platform_label}. Existing plug-ins are \
                 replaced; your presets and saved files stay."
            ),
        };
        let details = facts.join(" · ");
        let dark = ctx.theme() == egui::Theme::Dark;
        let rows = suites
            .iter()
            .map(|suite| InstallSuiteRow {
                name: suite.name.clone(),
                plugins_label: plural(suite.plugins_for(platform).count(), "plug-in", "plug-ins"),
                emblem: self
                    .emblems
                    .get(&(suite.id.clone(), dark))
                    .and_then(Clone::clone),
            })
            .collect();
        let custom_folders = match (self.new_dirs(), &self.standard_dirs) {
            (Some(dirs), Ok(standard)) => dirs != *standard,
            _ => false,
        };
        let location = if custom_folders {
            "Installs to the custom VST3, CLAP and user-guide folders you selected."
        } else {
            "Installs to your standard VST3, CLAP and user-guide folders."
        };
        Some(InstallOverlay {
            eyebrow: verb.eyebrow().to_owned(),
            title: install_heading(verb, &suites),
            description,
            details,
            confirm_label: install_confirm_label(verb, &suites),
            rows,
            location: location.to_owned(),
        })
    }

    fn setup_overlay(&self) -> Option<SetupOverlay> {
        let dialog = self.setup.as_ref().filter(|dialog| dialog.open)?;
        let busy = self.job.is_some();
        let title: String;
        let mut paragraphs = Vec::new();
        let mut notes = Vec::new();
        let mut accept_label = None;
        let mut show_desktop_checkbox = false;
        let mut open_installed = false;
        match &dialog.offer {
            Offer::Install { from, installed } => {
                let from = from.display();
                match installed {
                    None => {
                        title = format!("Install {APP_NAME} on this PC?");
                        paragraphs.push(format!(
                            "It's running from {from}. Installing puts it in Program Files \
                             with a Start menu shortcut, so it's easy to find whenever you \
                             want to check for plug-in updates. It keeps itself up to date there."
                        ));
                        accept_label = Some("Install".to_owned());
                        show_desktop_checkbox = true;
                        notes.push(
                            "Afterwards you can delete the downloaded copy. To uninstall the \
                             installer later, use Settings > Apps; your plug-ins stay installed."
                                .to_owned(),
                        );
                    }
                    Some(copy) if copy.is_current() => {
                        title = format!("{APP_NAME} is already installed");
                        let version = copy.version.as_ref().map(|v| format!(" {v}"));
                        paragraphs.push(format!(
                            "Version{} is installed on this PC, in Program Files. This is a \
                             downloaded copy (v{VERSION}, in {from}); use the installed one \
                             from the Start menu instead.",
                            version.unwrap_or_default()
                        ));
                        open_installed = true;
                    }
                    Some(copy) => {
                        title = format!("Update the installed {APP_NAME}?");
                        let version = match &copy.version {
                            Some(v) => format!("Version {v} is"),
                            None => "An older version is".to_owned(),
                        };
                        paragraphs.push(format!(
                            "{version} installed on this PC. Install this one (v{VERSION}, \
                             from {from}) in its place?"
                        ));
                        accept_label = Some(format!("Install v{VERSION}"));
                        show_desktop_checkbox = true;
                        open_installed = true;
                        notes.push(
                            "Afterwards you can delete the downloaded copy. To uninstall the \
                             installer later, use Settings > Apps; your plug-ins stay installed."
                                .to_owned(),
                        );
                    }
                }
            }
            Offer::MoveToApplications { from, translocated } => {
                title = format!("Move {APP_NAME} to Applications?");
                let folder = from.parent().unwrap_or(from).display();
                paragraphs.push(format!(
                    "It's running from {folder}. In Applications it's easy to find in \
                     Launchpad and Spotlight whenever you want to check for plug-in updates, \
                     and it can keep itself up to date."
                ));
                if *translocated {
                    notes.push(
                        "macOS is running it from a temporary read-only copy, so it can't update \
                         itself from here. Afterwards you can delete the copy in Downloads."
                            .to_owned(),
                    );
                }
                accept_label = Some("Move to Applications".to_owned());
            }
        }
        Some(SetupOverlay {
            title,
            paragraphs,
            notes,
            error: dialog.error.clone(),
            busy,
            accept_label,
            show_desktop_checkbox,
            open_installed,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InstallVerb {
    Install,
    Update,
    Reinstall,
}

impl InstallVerb {
    fn word(self) -> &'static str {
        match self {
            Self::Install => "Install",
            Self::Update => "Update",
            Self::Reinstall => "Reinstall",
        }
    }

    fn eyebrow(self) -> &'static str {
        match self {
            Self::Install => "CONFIRM INSTALL",
            Self::Update => "CONFIRM UPDATE",
            Self::Reinstall => "CONFIRM REINSTALL",
        }
    }
}

fn install_verb(statuses: &[SuiteStatus]) -> InstallVerb {
    if statuses.is_empty() {
        return InstallVerb::Install;
    }
    if statuses
        .iter()
        .all(|status| matches!(status, SuiteStatus::UpToDate { .. }))
    {
        return InstallVerb::Reinstall;
    }
    if statuses
        .iter()
        .all(|status| matches!(status, SuiteStatus::UpdateAvailable { .. }))
    {
        return InstallVerb::Update;
    }
    if statuses.len() > 1
        && statuses.iter().all(|status| {
            matches!(
                status,
                SuiteStatus::UpdateAvailable { .. }
                    | SuiteStatus::FoundOnDisk
                    | SuiteStatus::Missing { .. }
            )
        })
    {
        return InstallVerb::Update;
    }
    InstallVerb::Install
}

fn install_heading(verb: InstallVerb, suites: &[&Suite]) -> String {
    if suites.len() == 1 {
        format!("{} {}?", verb.word(), suites[0].name)
    } else {
        format!("{} {} suites?", verb.word(), suites.len())
    }
}

fn install_confirm_label(verb: InstallVerb, suites: &[&Suite]) -> String {
    if suites.len() == 1 {
        format!("{} {}", verb.word(), suites[0].name)
    } else {
        format!("{} {} suites", verb.word(), suites.len())
    }
}

fn short_status(status: &SuiteStatus) -> (&'static str, StatusTone) {
    match status {
        SuiteStatus::Unavailable => ("Unavailable", StatusTone::Error),
        SuiteStatus::NotInstalled => ("New", StatusTone::Accent),
        SuiteStatus::FoundOnDisk => ("Installed", StatusTone::Green),
        SuiteStatus::UpToDate { .. } => ("Up to date", StatusTone::Green),
        SuiteStatus::UpdateAvailable { .. } => ("Update available", StatusTone::Accent),
        SuiteStatus::Missing { .. } => ("Files missing", StatusTone::Error),
    }
}

fn suite_facts(suite: &Suite) -> Vec<String> {
    let platform = Platform::current();
    let plugins: Vec<&Plugin> = suite.plugins_for(platform).collect();
    let mut formats: Vec<String> = plugins
        .iter()
        .flat_map(|plugin| plugin.formats.iter())
        .map(|format| format.to_uppercase())
        .collect();
    formats.sort_by_key(|format| match format.as_str() {
        "VST3" => 0,
        "CLAP" => 1,
        _ => 2,
    });
    formats.dedup();
    let series = {
        let mut names: Vec<&str> = plugins
            .iter()
            .filter_map(|plugin| plugin.series.as_deref())
            .collect();
        names.sort_unstable();
        names.dedup();
        names.len()
    };
    let mut facts = vec![plural(plugins.len(), "plug-in", "plug-ins")];
    if series > 1 {
        facts.push(format!("{series} series"));
    }
    if let Some(download) = suite.download_for(platform) {
        facts.push(format!("{} download", human_size(download.size)));
    }
    if !formats.is_empty() {
        facts.push(formats.join(" + "));
    }
    if !suite.guides.is_empty() {
        facts.push(plural(suite.guides.len(), "PDF guide", "PDF guides"));
    }
    facts
}

fn plugin_specs(suite: &Suite, plugin: &Plugin) -> Vec<String> {
    let mut specs = Vec::new();
    let has_guide = suite.guides.iter().any(|guide| {
        guide
            .to_lowercase()
            .starts_with(&format!("{} ", plugin.name.to_lowercase()))
    });
    if has_guide {
        specs.push("PDF user guide included".to_owned());
    }
    let mut formats = plugin
        .formats
        .iter()
        .map(|format| format.to_uppercase())
        .collect::<Vec<_>>();
    formats.sort_by_key(|format| match format.as_str() {
        "VST3" => 0,
        "CLAP" => 1,
        _ => 2,
    });
    if !formats.is_empty() {
        specs.push(formats.join(" + "));
    }
    let platforms: Vec<&str> = ["windows", "macos", "linux"]
        .into_iter()
        .filter(|platform| plugin.platforms.iter().any(|present| present == platform))
        .map(|platform| match platform {
            "windows" => "Windows",
            "macos" => "macOS",
            "linux" => "Linux",
            other => other,
        })
        .collect();
    if !platforms.is_empty() {
        specs.push(platforms.join(" + "));
    }
    specs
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

fn local_now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc())
}

fn today() -> String {
    let now = local_now();
    pretty_date(&format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    ))
}

fn pretty_date(date: &str) -> String {
    let Some(date_part) = date.get(0..10) else {
        return date.to_owned();
    };
    let parts: Vec<&str> = date_part.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return date_part.to_owned();
    };
    let (year, month, day) = (*year, *month, *day);
    let month = match month {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "May",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Aug",
        "09" => "Sep",
        "10" => "Oct",
        "11" => "Nov",
        "12" => "Dec",
        _ => return date_part.to_owned(),
    };
    format!("{} {} {}", day.trim_start_matches('0'), month, year)
}

#[cfg(test)]
mod tests {
    use super::pretty_date;

    #[test]
    fn dates_are_rendered_as_day_month_year() {
        assert_eq!(pretty_date("2026-12-25T09:30:00Z"), "25 Dec 2026");
        assert_eq!(pretty_date("2026-01-05"), "5 Jan 2026");
        assert_eq!(pretty_date("not-a-date"), "not-a-date");
    }
}
