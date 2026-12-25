//! Apply the interface crate's requests to the installer's validated operations.

use vn_installer_ui::Intent;

use super::*;

impl InstallerApp {
    pub(super) fn handle_intents(
        &mut self,
        intents: impl IntoIterator<Item = Intent>,
        ctx: &egui::Context,
        frame: &mut eframe::Frame,
    ) {
        for intent in intents {
            self.handle_intent(intent, ctx, frame);
        }
    }

    fn handle_intent(&mut self, intent: Intent, ctx: &egui::Context, frame: &mut eframe::Frame) {
        match intent {
            Intent::RefreshCatalog => self.refresh(ctx),
            Intent::RequestInstall { suites } => {
                if !suites.is_empty() {
                    self.install_confirm = Some(Action::Install(suites));
                    ctx.request_repaint();
                }
            }
            Intent::ConfirmInstall => {
                if let Some(action) = self.install_confirm.take() {
                    self.request(action, ctx);
                }
            }
            Intent::CancelInstall => {
                self.install_confirm = None;
                ctx.request_repaint();
            }
            Intent::RequestRemove { suite } => self.open_remove(suite),
            Intent::RemoveConfirmed { delete_data } => {
                if let Some(dialog) = self.remove.take() {
                    let data = delete_data && !dialog.data.is_empty();
                    self.request(
                        Action::Uninstall {
                            id: dialog.id,
                            data,
                        },
                        ctx,
                    );
                }
            }
            Intent::RemoveCancelled => self.remove = None,
            Intent::OpenSavedData { index } => {
                if let Some((path, _)) = self
                    .remove
                    .as_ref()
                    .and_then(|dialog| dialog.data.get(index))
                {
                    open_folder(path);
                }
            }
            Intent::ConfirmWithDaw => {
                if let Some((action, _)) = self.confirm.take() {
                    self.run(action, ctx);
                }
            }
            Intent::CancelWithDaw => self.confirm = None,
            Intent::SetupAccept { desktop } => {
                if let Some(offer) = self.setup.as_ref().map(|dialog| dialog.offer.clone()) {
                    let result = setup::accept(&offer, desktop);
                    self.relaunch(result);
                }
            }
            Intent::SetupOpenInstalled => {
                if let Some(Offer::Install {
                    installed: Some(copy),
                    ..
                }) = self.setup.as_ref().map(|dialog| &dialog.offer)
                {
                    self.relaunch(Ok(Relaunch::Exe(copy.exe.clone())));
                }
            }
            Intent::SetupLater => {
                if let Some(dialog) = &mut self.setup {
                    dialog.open = false;
                    dialog.error = None;
                }
            }
            Intent::SetupShow => {
                if let Some(dialog) = &mut self.setup {
                    dialog.open = true;
                }
            }
            Intent::SetupDismiss => self.setup = None,
            Intent::SelfUpdate => self.apply_self_update(ctx),
            Intent::SetTheme(choice) => {
                let mode = match choice {
                    ThemeChoice::Light => ThemeMode::Light,
                    ThemeChoice::Dark => ThemeMode::Dark,
                };
                self.set_theme(ctx, mode);
            }
            Intent::OpenUserGuides { suite } => {
                let name = self
                    .catalog
                    .as_ref()
                    .and_then(|catalog| catalog.suite(&suite))
                    .map(|suite| suite.name.clone());
                if let (Some(name), Some(installed), Some(dirs)) =
                    (name, self.installed.suites.get(&suite), self.new_dirs())
                {
                    let guides = installed.dirs_or(&dirs).guides.join(name);
                    if guides.is_dir() {
                        open_folder(&guides);
                    }
                }
            }
            Intent::PickFolder { slot } => {
                self.pick_folder(folder_kind(slot), frame);
                self.start_scan(ctx);
            }
            Intent::ResetFolder { slot } => {
                self.reset_folder(folder_kind(slot));
                self.start_scan(ctx);
            }
            Intent::CopyPath { slot } => {
                let kind = folder_kind(slot);
                if let Some(path) = self.new_dirs().map(|dirs| dirs.get(kind).to_path_buf()) {
                    ctx.copy_text(path.display().to_string());
                    self.copied = Some((kind, Instant::now()));
                    ctx.request_repaint_after(COPIED_FOR);
                }
            }
            Intent::OpenFolder { slot } => {
                if let Some(path) = self
                    .new_dirs()
                    .map(|dirs| dirs.get(folder_kind(slot)).to_path_buf())
                {
                    open_folder(&path);
                }
            }
            Intent::ClearLog => self.log.clear(),
            Intent::DismissSettingsError => self.settings_error = None,
            Intent::CancelJob => {
                if let Some(job) = &self.job {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
            Intent::OpenUrl { url } => {
                let _ = open::that(url);
            }
            Intent::PreviewRequested { name } => {
                self.previews.request(ctx, &name);
                ctx.request_repaint();
            }
        }
    }
}
