//! The rack-faceplate layout.
//!
//! State and installer actions stay in `app.rs`; this module owns only the drawing of the suite
//! library, the plug-in browser and the staged preview.

use super::*;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Id, Key, Label, Layout, Margin, Pos2,
    Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, TextFormat, Ui, Vec2, text::LayoutJob,
};

const SUITE_ROW_HEIGHT: f32 = 54.0;
const PLUGIN_ROW_HEIGHT: f32 = 47.0;
const FOLDERS_ROW_HEIGHT: f32 = 49.0;
/// Keep the top-bar date current when the window stays open across midnight.
const DATE_REFRESH: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SuiteTone {
    Accent,
    Green,
    Error,
}

struct HeaderButton {
    label: String,
    icon: Option<Icon>,
    kind: ButtonKind,
    enabled: bool,
    action: UiAction,
}

#[derive(Default)]
struct SearchEvents {
    changed: bool,
    focus_first: bool,
}

impl InstallerApp {
    /// Draw the whole installed window. Returns whether Check for updates asked for a refresh.
    pub(super) fn rack_ui(&mut self, ui: &mut Ui, actions: &mut Vec<UiAction>) -> bool {
        let ctx = ui.ctx().clone();
        let dark = ui.visuals().dark_mode;
        self.load_emblems(&ctx, dark);
        self.ensure_selection();
        let pal = Palette::for_dark(dark);
        let width = ui.available_width();
        let metrics = ui::metrics(width);
        let catalog = self.catalog.clone();
        let mut refresh = false;

        egui::Panel::left("sidebar")
            .exact_size(metrics.sidebar)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.sidebar)
                    .inner_margin(Margin::symmetric(18, 24)),
            )
            .show(ui, |ui| {
                self.sidebar(ui, &pal, catalog.as_ref(), actions);
            });

        let top = egui::Panel::top("top")
            .exact_size(60.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.bg)
                    .inner_margin(Margin::symmetric(metrics.padding as i8, 0)),
            )
            .show(ui, |ui| {
                refresh = self.top_bar(ui, &pal, catalog.as_ref(), actions);
            });
        let top_rect = top.response.rect;
        ui.painter().hline(
            top_rect.x_range(),
            top_rect.bottom() - 0.5,
            Stroke::new(1.0, pal.line),
        );

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.bg)
                    .inner_margin(Margin::symmetric(metrics.padding as i8, 0)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut footer = egui::Panel::bottom("main-footer")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(egui::Frame::new().fill(pal.bg).inner_margin(Margin {
                        left: 0,
                        right: 0,
                        top: 0,
                        bottom: 19,
                    }));
                if self.folders_open {
                    footer =
                        footer.exact_size(expanded_folders_height(ctx.content_rect().height()));
                }
                footer.show(ui, |ui| {
                    self.footer(ui, &pal, actions);
                });

                ui.add_space(22.0);
                self.banners(ui, actions);

                if let Some(catalog) = catalog.as_ref() {
                    if let Some(suite) = self.selected_suite(catalog) {
                        self.suite_header(ui, &pal, suite, actions);
                        ui.add_space(16.0);
                        self.suite_facts(ui, &pal, suite);
                        ui.add_space(14.0);
                        self.plugin_browser(ui, &pal, &metrics, suite);
                    }
                } else {
                    self.loading_placeholder(ui, &pal);
                }
            });

        refresh
    }

    // ------------------------------------------------------------------ sidebar

    fn sidebar(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        catalog: Option<&Catalog>,
        actions: &mut Vec<UiAction>,
    ) {
        ui.set_width(ui.available_width());

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 11.0;
            if let Some(texture) = &self.app_icon {
                let size = texture.size_vec2() * (APP_ICON_HEIGHT / texture.size_vec2().y);
                ui.add(
                    egui::Image::from_texture((texture.id(), size))
                        .fit_to_exact_size(size)
                        .corner_radius(9.0),
                );
            } else {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::splat(APP_ICON_HEIGHT), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(9), pal.accent_soft);
                ui.painter()
                    .circle_stroke(rect.center(), 15.0, Stroke::new(2.0, pal.accent));
            }
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(ui::text("VSTCraft", 16.0, Weight::Semibold, pal.text));
                ui.add(egui::Label::new(ui::tracked(
                    "INSTALLER",
                    11.2,
                    Weight::Semibold,
                    pal.text_faint,
                    0.85,
                )));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(CornerRadius::same(13))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(ui::text(
                            format!("v{VERSION}"),
                            12.0,
                            Weight::Medium,
                            pal.text_faint,
                        ));
                    });
            });
        });

        ui.add_space(31.0);
        ui.label(ui::text("Plugin library", 27.0, Weight::Semibold, pal.text));
        ui.add_space(7.0);

        let (updates, new) = self.pending_installs(catalog);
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
                    catalog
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
        ui.add(egui::Label::new(ui::text(summary, 12.0, Weight::Regular, pal.text_muted)).wrap());
        ui.add_space(16.0);

        let idle = self.job.is_none();
        let mut first_button = true;
        if !updates.is_empty() {
            let response = ui::button_full(
                ui,
                pal,
                "Update all",
                Some(Icon::Refresh),
                ButtonKind::Primary,
                idle,
            );
            if ui::clicked(ui, &response) {
                actions.push(UiAction::Run(Action::Install(updates.clone())));
            }
            first_button = false;
        }
        if !new.is_empty() {
            if !first_button {
                ui.add_space(7.0);
            }
            let (kind, icon) = if updates.is_empty() {
                (ButtonKind::Primary, Icon::Download)
            } else {
                (ButtonKind::Quiet, Icon::Download)
            };
            let response = ui::button_full(ui, pal, "Install all new", Some(icon), kind, idle);
            if ui::clicked(ui, &response) {
                actions.push(UiAction::Run(Action::Install(new.clone())));
            }
        }

        ui.add_space(22.0);
        ui.horizontal(|ui| {
            ui.add(Label::new(ui::tracked(
                "SUITES",
                11.2,
                Weight::Semibold,
                pal.text_faint,
                0.85,
            )));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let count = catalog
                    .map(|catalog| catalog.manifest.suites.len())
                    .unwrap_or(0);
                ui.label(ui::text(
                    count.to_string(),
                    12.0,
                    Weight::Regular,
                    pal.text_faint,
                ));
            });
        });
        ui.add_space(6.0);

        let footer_height = 49.0;
        let list_height = (ui.available_height() - footer_height).max(0.0);
        if let Some(catalog) = catalog {
            ScrollArea::vertical()
                .id_salt("suite-list")
                .max_height(list_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let platform = Platform::current();
                    for suite in &catalog.manifest.suites {
                        let status = self
                            .status_of(&suite.id)
                            .unwrap_or(SuiteStatus::Unavailable);
                        let count = suite.plugins_for(platform).count();
                        let selected = self.selected_suite.as_deref() == Some(suite.id.as_str());
                        let response = self.suite_row(ui, pal, suite, &status, count, selected);
                        if ui::clicked(ui, &response) {
                            response.request_focus();
                            self.select_suite(&suite.id);
                        }
                    }
                });
        }

        let remaining = ui.available_height();
        if remaining > 0.0 {
            ui.add_space((remaining - footer_height).max(0.0));
        }
        ui.add_space(12.0);
        ui::rule(ui, pal.line);
        ui.add_space(10.0);
        let dark = ui.visuals().dark_mode as usize;
        ui.horizontal(|ui| {
            ui.add(Label::new(ui::tracked(
                "MADE BY",
                11.0,
                Weight::Semibold,
                pal.text_faint,
                0.75,
            )));
            if let Some(texture) = &self.crafted_audio[dark] {
                let size = texture.size_vec2() * (BRAND_HEIGHT / texture.size_vec2().y);
                ui.add(
                    egui::Image::from_texture((texture.id(), size))
                        .fit_to_exact_size(size)
                        .tint(pal.text),
                );
            } else {
                ui.label(ui::text(
                    "Crafted Audio",
                    12.0,
                    Weight::Medium,
                    pal.text_faint,
                ));
            }
        });
    }

    fn pending_installs(&self, catalog: Option<&Catalog>) -> (Vec<String>, Vec<String>) {
        let mut updates = Vec::new();
        let mut new = Vec::new();
        if let Some(catalog) = catalog {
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

    fn suite_row(
        &self,
        ui: &mut Ui,
        pal: &Palette,
        suite: &Suite,
        status: &SuiteStatus,
        count: usize,
        selected: bool,
    ) -> Response {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), SUITE_ROW_HEIGHT),
            Sense::click(),
        );
        let hovered = response.hovered();
        let painter = ui.painter().with_clip_rect(rect.expand(1.0));

        if selected {
            painter.rect_filled(rect, CornerRadius::same(10), pal.selected_bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(1.0, pal.selected_border),
                StrokeKind::Inside,
            );
        } else if hovered {
            painter.rect_filled(rect, CornerRadius::same(10), pal.surface_hover);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                CornerRadius::same(12),
                Stroke::new(2.0, pal.accent),
                StrokeKind::Outside,
            );
        }

        let avatar = Rect::from_center_size(
            Pos2::new(rect.left() + 9.0 + 19.0, rect.center().y),
            Vec2::splat(38.0),
        );
        if let Some(texture) = self
            .emblems
            .get(&(suite.id.clone(), pal.dark))
            .and_then(Option::as_ref)
        {
            let size = texture.size_vec2() * (avatar.width() / texture.size_vec2().x);
            egui::Image::from_texture((texture.id(), size))
                .fit_to_exact_size(Vec2::splat(avatar.width()))
                .corner_radius(9.0)
                .paint_at(ui, avatar);
        } else {
            painter.rect_filled(avatar, CornerRadius::same(9), pal.surface_hover);
            let initial = suite.name.chars().next().unwrap_or('?').to_string();
            painter.text(
                avatar.center(),
                Align2::CENTER_CENTER,
                initial,
                Weight::Semibold.font(18.0),
                pal.text,
            );
        }

        let text_x = avatar.right() + 10.0;
        let clip = Rect::from_min_max(
            Pos2::new(text_x, rect.top()),
            Pos2::new(rect.right() - 28.0, rect.bottom()),
        );
        let text_painter = ui.painter().with_clip_rect(clip);
        text_painter.text(
            Pos2::new(text_x, rect.top() + 9.5),
            Align2::LEFT_TOP,
            &suite.name,
            Weight::Semibold.font(12.5),
            pal.text,
        );
        let (short, tone) = short_status(status);
        let (color, halo) = match tone {
            SuiteTone::Accent => (pal.led, pal.led_halo),
            SuiteTone::Green => (pal.green, pal.green_halo),
            SuiteTone::Error => (pal.error, pal.error.gamma_multiply(0.2)),
        };
        let meta = format!("{} · {}", short, plural(count, "plug-in", "plug-ins"));
        ui::paint_meta_dot_text(
            &text_painter,
            text_x,
            rect.top() + 34.0,
            color,
            halo,
            &meta,
            Weight::Regular.font(12.0),
        );

        if selected || hovered {
            let arrow = Rect::from_center_size(
                Pos2::new(rect.right() - 18.0, rect.center().y),
                Vec2::splat(13.0),
            );
            ui::paint_icon(
                &painter,
                arrow,
                Icon::ArrowRight,
                if selected { pal.accent } else { pal.text_faint },
            );
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let name = suite.name.clone();
        response.widget_info(move || {
            egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, name.clone())
        });
        response
    }

    // ------------------------------------------------------------------ top bar

    fn top_bar(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        catalog: Option<&Catalog>,
        actions: &mut Vec<UiAction>,
    ) -> bool {
        let mut refresh = false;
        ui.horizontal_centered(|ui| {
            let (led_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui::paint_led(
                ui.painter(),
                led_rect.center(),
                pal.green,
                pal.green_halo,
                3.0,
            );
            ui.label(ui::text(
                "Latest release",
                12.0,
                Weight::Regular,
                pal.text_muted,
            ));
            if let Some(catalog) = catalog {
                ui.label(ui::text(
                    catalog.manifest.tag.as_str(),
                    12.0,
                    Weight::Semibold,
                    pal.text,
                ))
                .on_hover_text(format!("Released {}", pretty_date(&catalog.manifest.date)));
                ui.label(ui::text(
                    format!("·  Today, {}", today()),
                    12.0,
                    Weight::Regular,
                    pal.text_faint,
                ));
                ui.ctx().request_repaint_after(DATE_REFRESH);
            } else {
                ui.label(ui::text("Loading…", 12.0, Weight::Regular, pal.text_faint));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let enabled = !self.loading && self.job.is_none();
                let response = ui::button_small(
                    ui,
                    pal,
                    "Check for updates",
                    Some(Icon::Refresh),
                    ButtonKind::Quiet,
                    enabled,
                );
                if ui::clicked(ui, &response) {
                    refresh = true;
                }
                let dark = ui.visuals().dark_mode;
                let (icon, next, tip) = if dark {
                    (Icon::Sun, ThemeMode::Light, "Switch to light theme")
                } else {
                    (Icon::Moon, ThemeMode::Dark, "Switch to dark theme")
                };
                let response = ui::icon_button(ui, pal, icon, true, tip);
                if ui::clicked(ui, &response) {
                    actions.push(UiAction::SetTheme(next));
                }
                if self.loading || self.scanning {
                    ui.add(egui::Spinner::new().size(15.0).color(pal.accent));
                }
            });
        });
        refresh
    }

    // ------------------------------------------------------------------ main top

    fn loading_placeholder(&self, ui: &mut Ui, pal: &Palette) {
        ui.add_space(72.0);
        ui.vertical_centered(|ui| {
            if self.loading {
                ui.add(egui::Spinner::new().size(22.0).color(pal.accent));
                ui.add_space(10.0);
                ui.label(ui::text(
                    "Reading the latest release…",
                    14.0,
                    Weight::Medium,
                    pal.text_muted,
                ));
            } else {
                ui.label(ui::text(
                    "No release loaded. Use Check for updates to try again.",
                    14.0,
                    Weight::Medium,
                    pal.text_muted,
                ));
            }
        });
    }

    fn suite_header(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        suite: &Suite,
        actions: &mut Vec<UiAction>,
    ) {
        let status = self
            .status_of(&suite.id)
            .unwrap_or(SuiteStatus::Unavailable);
        let new_dirs = self.new_dirs();
        let idle = self.job.is_none();
        let has_saved_files = suite_data_dirs(&suite.name).iter().any(|dir| dir.exists());
        let can_uninstall = self.can_uninstall(&suite.id);
        let buttons = build_buttons(
            self,
            suite,
            &status,
            new_dirs.as_ref(),
            idle,
            can_uninstall,
            has_saved_files,
        );
        let button_gap = 7.0;
        let actions_width = if buttons.is_empty() {
            0.0
        } else {
            buttons
                .iter()
                .map(|button| ui::button_width(ui, &button.label, button.icon, 40.0, 12.0))
                .sum::<f32>()
                + button_gap * (buttons.len() - 1) as f32
        };
        let content_width = ui.available_width();
        let text_width = (content_width - 58.0 - 15.0 - actions_width - 15.0).max(170.0);
        let description_font = Weight::Regular.font(14.0);
        let description_height = ui
            .painter()
            .layout(
                suite.description.clone(),
                description_font.clone(),
                pal.text_muted,
                ui::ch_width(ui, description_font, pal.text_muted, 68.0).min(text_width),
            )
            .size()
            .y;
        let title_height = ui
            .painter()
            .layout_no_wrap(suite.name.clone(), Weight::Semibold.font(25.0), pal.text)
            .size()
            .y;
        // Keep the designed header height for normal copy, but let unusually long suite
        // descriptions grow instead of spilling into the facts row.
        let base_height: f32 = if content_width < 760.0 { 92.0 } else { 78.0 };
        let header_height = base_height.max(title_height + 6.0 + description_height + 4.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 15.0;
            if let Some(texture) = self
                .emblems
                .get(&(suite.id.clone(), pal.dark))
                .and_then(Option::as_ref)
            {
                let size = texture.size_vec2() * (58.0 / texture.size_vec2().x);
                let response = ui.allocate_exact_size(Vec2::splat(58.0), Sense::hover()).1;
                egui::Image::from_texture((texture.id(), size))
                    .fit_to_exact_size(Vec2::splat(58.0))
                    .corner_radius(13.0)
                    .paint_at(ui, response.rect);
                let painter = ui.painter();
                painter.rect_stroke(
                    response.rect,
                    CornerRadius::same(13),
                    Stroke::new(1.0, pal.line),
                    StrokeKind::Inside,
                );
            } else {
                let response = ui.allocate_exact_size(Vec2::splat(58.0), Sense::hover()).1;
                ui.painter()
                    .rect_filled(response.rect, CornerRadius::same(13), pal.surface_hover);
                let initial = suite.name.chars().next().unwrap_or('?').to_string();
                ui.painter().text(
                    response.rect.center(),
                    Align2::CENTER_CENTER,
                    initial,
                    Weight::Semibold.font(25.0),
                    pal.text,
                );
            }

            ui.allocate_ui_with_layout(
                Vec2::new(text_width, header_height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(text_width);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(ui::text(
                            suite.name.as_str(),
                            25.0,
                            Weight::Semibold,
                            pal.text,
                        ));
                        let (short, tone) = short_status(&status);
                        let (fg, bg, border, led) = match tone {
                            SuiteTone::Accent => {
                                (pal.accent_text, pal.accent_soft, pal.accent_border, pal.led)
                            }
                            SuiteTone::Green => (
                                pal.green,
                                Color32::from_rgba_unmultiplied(46, 122, 73, 25),
                                pal.green,
                                pal.green,
                            ),
                            SuiteTone::Error => (
                                pal.error,
                                pal.error.gamma_multiply(0.14),
                                pal.error.gamma_multiply(0.4),
                                pal.error,
                            ),
                        };
                        let pill_response = ui::pill(ui, pal, short, fg, bg, border, led);
                        pill_response.on_hover_text(status.label());
                    });
                    ui.add_space(6.0);
                    let width = ui::ch_width(ui, Weight::Regular.font(14.0), pal.text_muted, 68.0)
                        .min(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.set_width(width);
                        ui.add(
                            Label::new(ui::text(
                                suite.description.clone(),
                                14.0,
                                Weight::Regular,
                                pal.text_muted,
                            ))
                            .wrap(),
                        );
                    });
                },
            );
            if !buttons.is_empty() {
                ui.allocate_ui_with_layout(
                    Vec2::new(actions_width, header_height),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = button_gap;
                        for button in buttons.into_iter().rev() {
                            let response = ui::button(
                                ui,
                                pal,
                                &button.label,
                                button.icon,
                                button.kind,
                                button.enabled,
                            );
                            if ui::clicked(ui, &response) {
                                actions.push(button.action);
                            }
                        }
                    },
                );
            }
        });
    }

    fn suite_facts(&self, ui: &mut Ui, pal: &Palette, suite: &Suite) {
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

        let mut facts = vec![format!(
            "{} {}",
            plugins.len(),
            if plugins.len() == 1 {
                "plug-in"
            } else {
                "plug-ins"
            }
        )];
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

        ui::rule(ui, pal.line);
        ui.add_space(10.0);
        ui.add(
            Label::new(ui::text(
                facts.join("  ·  "),
                12.0,
                Weight::Regular,
                pal.text_muted,
            ))
            .wrap(),
        );
        ui.add_space(10.0);
        ui::rule(ui, pal.line);
    }

    // ------------------------------------------------------------------ plug-in browser

    fn plugin_browser(&mut self, ui: &mut Ui, pal: &Palette, metrics: &ui::Metrics, suite: &Suite) {
        let area = ui.available_size();
        ui.spacing_mut().item_spacing.x = metrics.gap;
        ui.horizontal_top(|ui| {
            let list_width = metrics.list.min((area.x - 230.0 - metrics.gap).max(160.0));
            ui.allocate_ui_with_layout(
                Vec2::new(list_width, area.y),
                Layout::top_down(Align::Min),
                |ui| {
                    self.plugin_browser_list(ui, pal, suite);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width().max(0.0), area.y),
                Layout::top_down(Align::Min),
                |ui| {
                    ScrollArea::vertical()
                        .id_salt("plugin-detail")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.plugin_detail(ui, pal, suite, area.y);
                        });
                },
            );
        });
    }

    fn plugin_browser_list(&mut self, ui: &mut Ui, pal: &Palette, suite: &Suite) {
        let total = suite.plugins_for(Platform::current()).count();
        ui.horizontal(|ui| {
            ui.label(ui::text(
                "Browse plug-ins",
                15.0,
                Weight::Semibold,
                pal.text,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let count = if self.plugin_query.trim().is_empty() {
                    total.to_string()
                } else {
                    format!("{} of {}", self.visible_plugins(suite).len(), total)
                };
                ui.label(ui::text(count, 12.0, Weight::Regular, pal.text_faint));
            });
        });
        ui.add_space(9.0);
        let events = self.plugin_search_field(ui, pal, total);
        let visible = self.visible_plugins(suite);
        if events.changed {
            let current_still_visible = self
                .selected_plugins
                .get(&suite.id)
                .is_some_and(|name| visible.iter().any(|plugin| &plugin.name == name));
            if !current_still_visible && let Some(first) = visible.first() {
                self.selected_plugins
                    .insert(suite.id.clone(), first.name.clone());
            }
        }
        if events.focus_first {
            self.focus_plugin = visible.first().map(|plugin| plugin.name.clone());
        }
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("plugin-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if visible.is_empty() {
                    ui.add_space(16.0);
                    let message = if total == 0 {
                        "No plug-ins are available for this platform in this release.".to_owned()
                    } else if !self.plugin_query.trim().is_empty() {
                        format!(
                            "No plug-ins match “{}”. Try a name, role, or description.",
                            self.plugin_query.trim()
                        )
                    } else {
                        "No plug-ins in this suite.".to_owned()
                    };
                    ui.add(
                        Label::new(ui::text(message, 12.5, Weight::Regular, pal.text_muted)).wrap(),
                    );
                    return;
                }

                let grouped = suite.plugins.iter().any(|plugin| plugin.series.is_some());
                let mut last_series: Option<&str> = None;
                let mut ids: Vec<(String, Id)> = Vec::new();
                let mut click_target: Option<String> = None;
                let mut nav_target: Option<usize> = None;
                let scroll = self.scroll_plugin_into_view;
                let mut focus_for = self.focus_plugin.clone();

                for (index, plugin) in visible.iter().enumerate() {
                    if grouped && plugin.series.as_deref() != last_series {
                        if let Some(series) = plugin.series.as_deref() {
                            let count = visible
                                .iter()
                                .filter(|other| other.series.as_deref() == Some(series))
                                .count();
                            self.series_header(ui, pal, series, count);
                        }
                        last_series = plugin.series.as_deref();
                    }
                    let selected = self
                        .selected_plugins
                        .get(&suite.id)
                        .is_some_and(|name| name == &plugin.name);
                    let response = self.plugin_row(ui, pal, suite, plugin, selected);
                    if selected && scroll {
                        response.scroll_to_me(Some(Align::Center));
                    }
                    if focus_for.as_deref() == Some(plugin.name.as_str()) {
                        response.request_focus();
                        focus_for = None;
                    }
                    if ui::clicked(ui, &response) {
                        response.request_focus();
                        click_target = Some(plugin.name.clone());
                    }
                    if response.has_focus() {
                        let (down, up, home, end) = ui.input(|input| {
                            (
                                input.key_pressed(Key::ArrowDown),
                                input.key_pressed(Key::ArrowUp),
                                input.key_pressed(Key::Home),
                                input.key_pressed(Key::End),
                            )
                        });
                        if down {
                            nav_target = Some((index + 1).min(visible.len() - 1));
                        } else if up {
                            nav_target = Some(index.saturating_sub(1));
                        } else if home {
                            nav_target = Some(0);
                        } else if end {
                            nav_target = Some(visible.len() - 1);
                        }
                    }
                    ids.push((plugin.name.clone(), response.id));
                }

                self.scroll_plugin_into_view = false;
                self.focus_plugin = focus_for;
                if let Some(target) = click_target {
                    self.select_plugin(&suite.id, &target, false);
                }
                if let Some(target) = nav_target
                    && let Some(plugin) = visible.get(target)
                {
                    let name = plugin.name.clone();
                    if let Some((_, id)) = ids.iter().find(|(existing, _)| existing == &name) {
                        ui.memory_mut(|memory| memory.request_focus(*id));
                    }
                    self.focus_plugin = Some(name.clone());
                    self.select_plugin(&suite.id, &name, true);
                }
            });
    }

    fn plugin_search_field(&mut self, ui: &mut Ui, pal: &Palette, total: usize) -> SearchEvents {
        let hint = format!("Search {}", plural(total, "plug-in", "plug-ins"));
        let has_query = !self.plugin_query.is_empty();
        let field = egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 36.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        ui::paint_icon(ui.painter(), icon_rect, Icon::Search, pal.text_faint);
                        let search_id = ui.make_persistent_id(egui::IdSalt::new("plugin-search"));
                        let had_focus = ui.memory(|memory| memory.has_focus(search_id));
                        if (had_focus || self.search_was_focused)
                            && ui.input(|input| input.key_pressed(Key::Escape))
                            && !self.plugin_query.is_empty()
                        {
                            self.plugin_query.clear();
                        }
                        let has_query = !self.plugin_query.is_empty();
                        let width =
                            (ui.available_width() - if has_query { 23.0 } else { 0.0 }).max(20.0);
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.plugin_query)
                                .id_salt("plugin-search")
                                .frame(egui::Frame::new())
                                .margin(Margin::ZERO)
                                .font(Weight::Regular.font(12.5))
                                .text_color(pal.text)
                                .hint_text(hint)
                                .align(egui::Align2::LEFT_CENTER)
                                .desired_width(width),
                        );
                        if has_query {
                            let (clear_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                            let clear_id = ui.make_persistent_id("plugin-search-clear");
                            let clear = ui.interact(clear_rect, clear_id, Sense::click());
                            clear.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::accesskit::Role::Button,
                                    true,
                                    "Clear search",
                                )
                            });
                            let color = if clear.hovered() {
                                pal.text
                            } else {
                                pal.text_faint
                            };
                            ui::paint_icon(
                                ui.painter(),
                                clear_rect.shrink(5.0),
                                Icon::Close,
                                color,
                            );
                            if clear.clicked() {
                                self.plugin_query.clear();
                            }
                        }
                        (response, had_focus)
                    },
                )
                .inner
            });
        let (response, had_focus) = field.inner;
        let focused = response.has_focus() || had_focus;
        self.search_was_focused = response.has_focus();
        if focused {
            ui.painter().rect_stroke(
                field.response.rect,
                CornerRadius::same(9),
                Stroke::new(1.0, pal.accent),
                StrokeKind::Inside,
            );
        }
        SearchEvents {
            changed: response.changed() || (has_query && self.plugin_query.is_empty()),
            focus_first: focused && ui.input(|input| input.key_pressed(Key::ArrowDown)),
        }
    }

    fn series_header(&self, ui: &mut Ui, pal: &Palette, series: &str, count: usize) {
        ui.add_space(7.0);
        ui.horizontal(|ui| {
            ui.add(Label::new(ui::tracked(
                &series.to_uppercase(),
                11.0,
                Weight::Semibold,
                pal.text_faint,
                0.85,
            )));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(ui::text(
                    count.to_string(),
                    12.0,
                    Weight::Regular,
                    pal.text_faint,
                ));
            });
        });
        ui.add_space(4.0);
    }

    fn plugin_row(
        &self,
        ui: &mut Ui,
        pal: &Palette,
        suite: &Suite,
        plugin: &Plugin,
        selected: bool,
    ) -> Response {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), PLUGIN_ROW_HEIGHT),
            Sense::click(),
        );
        let hovered = response.hovered();
        let painter = ui.painter().with_clip_rect(rect.expand(1.0));
        if selected {
            painter.rect_filled(rect, CornerRadius::same(8), pal.selected_bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0, pal.selected_border),
                StrokeKind::Inside,
            );
        } else if hovered {
            painter.rect_filled(rect, CornerRadius::same(8), pal.surface_hover);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                CornerRadius::same(10),
                Stroke::new(2.0, pal.accent),
                StrokeKind::Outside,
            );
        }

        let text_x = rect.left() + 9.0;
        let clip = Rect::from_min_max(
            Pos2::new(text_x, rect.top()),
            Pos2::new(rect.right() - 27.0, rect.bottom()),
        );
        let text_painter = ui.painter().with_clip_rect(clip);
        let role = plugin_info::lookup(&suite.id, &plugin.name)
            .map(|info| info.role.as_str())
            .unwrap_or("");
        text_painter.text(
            Pos2::new(text_x, rect.top() + 8.0),
            Align2::LEFT_TOP,
            &plugin.name,
            Weight::Semibold.font(12.5),
            pal.text,
        );
        if !role.is_empty() {
            text_painter.text(
                Pos2::new(text_x, rect.top() + 25.0),
                Align2::LEFT_TOP,
                role,
                Weight::Regular.font(12.0),
                pal.text_faint,
            );
        }
        if selected || hovered {
            let arrow = Rect::from_center_size(
                Pos2::new(rect.right() - 19.0, rect.center().y),
                Vec2::splat(13.0),
            );
            ui::paint_icon(
                &painter,
                arrow,
                Icon::ArrowRight,
                if selected { pal.accent } else { pal.text_faint },
            );
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let name = plugin.name.clone();
        response.widget_info(move || {
            egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, name.clone())
        });
        response
    }

    // ------------------------------------------------------------------ detail pane

    fn plugin_detail(&mut self, ui: &mut Ui, pal: &Palette, suite: &Suite, viewport_height: f32) {
        let detail_top = ui.cursor().top();
        let visible_count = suite.plugins_for(Platform::current()).count();
        let Some(plugin) = self.selected_plugin(suite) else {
            ui.add_space(30.0);
            let message = if visible_count == 0 {
                "No plug-ins are available for this platform in this release."
            } else {
                "Select a plug-in to see its interface and details."
            };
            ui.add(Label::new(ui::text(message, 14.0, Weight::Regular, pal.text_muted)).wrap());
            return;
        };
        let info = plugin_info::lookup(&suite.id, &plugin.name);
        if let Some(info) = info {
            self.previews.request(ui.ctx(), &info.preview);
        }
        let texture = info
            .and_then(|info| self.previews.texture(&info.preview))
            .map(|texture| (texture.id(), texture.size_vec2()));
        let preview_error = info
            .and_then(|info| self.previews.error(&info.preview))
            .map(str::to_owned);

        let viewport = ui.ctx().content_rect().height();
        // The mockup is a 100vh page with a 20-point margin around the window, so its
        // `clamp(246px, 35vh, 344px)` stage is 14 points taller than 35% of our client rect.
        let stage_height = (viewport * 0.35 + 14.0).clamp(246.0, 344.0);
        let (stage, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), stage_height),
            Sense::hover(),
        );
        let painter = ui.painter().with_clip_rect(stage);
        painter.rect_filled(stage, CornerRadius::same(12), pal.preview_bg);
        painter.rect_stroke(
            stage,
            CornerRadius::same(12),
            Stroke::new(1.0, pal.preview_line),
            StrokeKind::Inside,
        );

        if let Some((texture_id, texture_size)) = texture {
            let inner = stage.shrink(18.0);
            let scale = (inner.width() / texture_size.x)
                .min(inner.height() / texture_size.y)
                .max(0.01);
            let size = texture_size * scale;
            let image_rect = Rect::from_center_size(stage.center(), size);
            painter.rect_filled(
                image_rect.translate(Vec2::new(0.0, 7.0)).expand(2.0),
                CornerRadius::same(5),
                Color32::from_black_alpha(72),
            );
            egui::Image::from_texture((texture_id, texture_size))
                .fit_to_exact_size(size)
                .corner_radius(3.0)
                .paint_at(ui, image_rect);
        } else if let Some(error) = &preview_error {
            painter.text(
                stage.center() - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                "Preview unavailable",
                Weight::Semibold.font(13.0),
                pal.text_muted,
            );
            painter.text(
                stage.center() + Vec2::new(0.0, 12.0),
                Align2::CENTER_CENTER,
                error,
                Weight::Regular.font(11.5),
                pal.text_faint,
            );
        } else if info.is_some() {
            ui.put(stage, egui::Spinner::new().size(18.0).color(pal.accent));
        } else {
            painter.text(
                stage.center() - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                "No preview for this plug-in yet",
                Weight::Semibold.font(13.0),
                pal.text_muted,
            );
            painter.text(
                stage.center() + Vec2::new(0.0, 12.0),
                Align2::CENTER_CENTER,
                "The bundled browser will include one when it is available.",
                Weight::Regular.font(11.5),
                pal.text_faint,
            );
        }

        ui.add_space(15.0);
        ui.horizontal(|ui| {
            ui.label(ui::text(&plugin.name, 23.0, Weight::Semibold, pal.text));
            if let Some(info) = info {
                ui.label(ui::text(&info.role, 12.5, Weight::Medium, pal.accent_text));
            }
        });
        ui.add_space(3.0);
        let current: Vec<&Plugin> = suite.plugins_for(Platform::current()).collect();
        let index = current
            .iter()
            .position(|candidate| candidate.name == plugin.name)
            .unwrap_or(0);
        let mut parts = Vec::new();
        if let Some(series) = plugin.series.as_deref() {
            parts.push(series.to_owned());
        }
        parts.push(format!("Plug-in {} of {}", index + 1, current.len()));
        ui.label(ui::text(
            parts.join(" · "),
            12.0,
            Weight::Regular,
            pal.text_faint,
        ));
        if let Some(info) = info
            && !info.description.is_empty()
        {
            ui.add_space(9.0);
            let width = ui::ch_width(ui, Weight::Regular.font(14.5), pal.text, 68.0)
                .min(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_width(width);
                ui.add(
                    Label::new(ui::text(
                        info.description.clone(),
                        14.5,
                        Weight::Regular,
                        pal.text,
                    ))
                    .wrap(),
                );
            });
        }
        let specs = self.plugin_specs(suite, plugin);
        if !specs.is_empty() {
            ui.add_space(10.0);
            ui.add(
                Label::new(ui::text(
                    specs.join("  ·  "),
                    12.0,
                    Weight::Regular,
                    pal.text_muted,
                ))
                .wrap(),
            );
        }

        let total = current.len();
        let mut job = LayoutJob::default();
        job.append(
            "Included in ",
            0.0,
            TextFormat {
                font_id: Weight::Regular.font(12.0),
                color: pal.text_muted,
                ..Default::default()
            },
        );
        job.append(
            &suite.name,
            0.0,
            TextFormat {
                font_id: Weight::Semibold.font(12.0),
                color: pal.text,
                ..Default::default()
            },
        );
        job.append(
            &format!(
                " — installed with all {} and their user guides.",
                plural(total, "plug-in", "plug-ins")
            ),
            0.0,
            TextFormat {
                font_id: Weight::Regular.font(12.0),
                color: pal.text_muted,
                ..Default::default()
            },
        );
        let used = ui.cursor().top() - detail_top;
        let remaining = viewport_height - used;
        ui.add_space((remaining - 42.0).max(11.0));
        ui.horizontal_top(|ui| {
            ui.set_width(
                ui::ch_width(ui, Weight::Regular.font(12.0), pal.text_muted, 68.0)
                    .min(ui.available_width()),
            );
            ui.add_space(2.0);
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
            ui::paint_led(ui.painter(), dot.center(), pal.led, pal.led_halo, 2.5);
            ui.add(Label::new(job).wrap());
        });
    }

    fn plugin_specs(&self, suite: &Suite, plugin: &Plugin) -> Vec<String> {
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

    // ------------------------------------------------------------------ footer

    fn footer(&mut self, ui: &mut Ui, pal: &Palette, actions: &mut Vec<UiAction>) {
        if let Some(job) = &self.job {
            let title = job.title.clone();
            let step = job.step.clone();
            let cancel = job.cancel.clone();
            let downloaded = job.downloaded;
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.line))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(15.0).color(pal.accent));
                        ui.label(ui::text(&title, 12.5, Weight::Semibold, pal.text));
                        if !step.is_empty() {
                            ui.label(ui::text(&step, 12.0, Weight::Regular, pal.text_muted));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add_enabled(true, egui::Button::new("Cancel")).clicked() {
                                cancel.store(true, Ordering::Relaxed);
                            }
                        });
                    });
                    if let Some((done, total)) = downloaded {
                        let fraction = if total > 0 {
                            done as f32 / total as f32
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .desired_height(8.0)
                                .text(format!("{} / {}", human_size(done), human_size(total))),
                        );
                    }
                });
        }

        if !self.log.is_empty() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(ui::text("Activity", 12.0, Weight::Regular, pal.text_muted));
                if ui.small_button("Clear").clicked() {
                    actions.push(UiAction::ClearLog);
                }
            });
            ScrollArea::vertical()
                .id_salt("activity-log")
                .max_height(70.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (ok, line) in &self.log {
                        let color = if *ok { pal.text_muted } else { pal.error };
                        ui.add(Label::new(ui::text(line, 12.0, Weight::Regular, color)).wrap());
                    }
                });
        }

        self.install_folders(ui, pal, actions);

        if let Some(error) = &self.self_update_error {
            ui.add_space(4.0);
            ui.add(
                Label::new(ui::text(
                    format!("Installer update check: {error}"),
                    12.0,
                    Weight::Regular,
                    pal.text_faint,
                ))
                .wrap(),
            );
        }
    }

    fn install_folders(&mut self, ui: &mut Ui, pal: &Palette, actions: &mut Vec<UiAction>) {
        let (Some(dirs), Ok(standard)) = (self.new_dirs(), self.standard_dirs.clone()) else {
            return;
        };
        let idle = self.job.is_none();

        ui.add_space(if self.folders_open { 8.0 } else { 12.0 });
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), FOLDERS_ROW_HEIGHT),
            Sense::click(),
        );
        let hovered = response.hovered();
        let painter = ui.painter().with_clip_rect(rect.expand(1.0));
        painter.rect_filled(rect, CornerRadius::same(10), pal.ghost_bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, if hovered { pal.line_strong } else { pal.line }),
            StrokeKind::Inside,
        );
        if hovered {
            painter.rect_filled(rect, CornerRadius::same(10), pal.surface_hover);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                CornerRadius::same(12),
                Stroke::new(2.0, pal.accent),
                StrokeKind::Outside,
            );
        }

        let icon_box = Rect::from_center_size(
            Pos2::new(rect.left() + 12.0 + 14.5, rect.center().y),
            Vec2::splat(29.0),
        );
        painter.rect_filled(icon_box, CornerRadius::same(8), pal.surface_hover);
        ui::paint_icon(&painter, icon_box.shrink(7.0), Icon::Folder, pal.text_muted);
        let text_x = icon_box.right() + 11.0;
        let text_painter = ui.painter().with_clip_rect(Rect::from_min_max(
            Pos2::new(text_x, rect.top()),
            Pos2::new(rect.right() - 30.0, rect.bottom()),
        ));
        text_painter.text(
            Pos2::new(text_x, rect.top() + 9.0),
            Align2::LEFT_TOP,
            "Install folders",
            Weight::Semibold.font(12.0),
            pal.text,
        );
        let subtitle = if self.folders_open {
            "New installs go here; installed suites update in place"
        } else {
            "Folders for VST3, CLAP and user guides"
        };
        text_painter.text(
            Pos2::new(text_x, rect.top() + 26.0),
            Align2::LEFT_TOP,
            subtitle,
            Weight::Regular.font(12.0),
            pal.text_faint,
        );
        let chevron = Rect::from_center_size(
            Pos2::new(rect.right() - 20.0, rect.center().y),
            Vec2::splat(14.0),
        );
        ui::paint_icon(&painter, chevron, Icon::ChevronDown, pal.text_faint);
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if ui::clicked(ui, &response) {
            response.request_focus();
            self.folders_open = !self.folders_open;
        }
        let open = self.folders_open;
        response.widget_info(move || {
            egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, open, "Install folders")
        });

        if !self.folders_open {
            return;
        }

        ui.add_space(6.0);
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("folder-settings-scroll")
                    .max_height(ui.available_height().max(0.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Grid::new("folders")
                            .num_columns(3)
                            .min_row_height(26.0)
                            .spacing([12.0, 4.0])
                            .show(ui, |ui| {
                                for kind in FolderKind::ALL {
                                    let dir = dirs.get(kind);
                                    let is_standard = dir == standard.get(kind);
                                    ui.label(ui::text(kind.label(), 12.0, Weight::Regular, pal.text_muted));
                                    ui.add(
                                        Label::new(ui::text(
                                            dir.display().to_string(),
                                            12.0,
                                            Weight::Regular,
                                            pal.text_muted,
                                        ))
                                        .extend(),
                                    )
                                    .on_hover_text(if is_standard {
                                        "The standard folder"
                                    } else {
                                        "Your folder"
                                    });
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add_enabled(idle, egui::Button::new("Change…").small())
                                            .on_hover_text(
                                                "Pick another folder, or make a new one",
                                            )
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
                                        let label = if just_copied {
                                            "Copied!"
                                        } else {
                                            "Copy path"
                                        };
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

                        let custom_plugins = [FolderKind::Vst3, FolderKind::Clap]
                            .iter()
                            .any(|&kind| dirs.get(kind) != standard.get(kind));
                        if custom_plugins {
                            ui.add_space(4.0);
                            ui.add(
                                Label::new(ui::text(
                                    "You're using your own plug-in folder. Your DAW won't find these \
                                     plug-ins until you add the folder to its plug-in locations \
                                     (usually under Preferences or Plug-in Manager), using \"Copy \
                                     path\" above, then rescan.",
                                    12.0,
                                    Weight::Regular,
                                    pal.warn,
                                ))
                                .wrap(),
                            );
                        }
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add(Label::new(ui::text(
                                "Pro Tools loads only AAX plug-ins. To use these plug-ins there, \
                                 load their VST3 versions inside a free host plug-in such as ",
                                12.0,
                                Weight::Regular,
                                pal.text_muted,
                            )).wrap());
                            ui.hyperlink_to(
                                ui::text("Plugin Buddy", 12.0, Weight::Regular, pal.accent_text),
                                "https://www.modalics.com/products/plugin-buddy-free",
                            );
                            ui.add(Label::new(ui::text(
                                " (AAX, Windows and macOS).",
                                12.0,
                                Weight::Regular,
                                pal.text_muted,
                            )).wrap());
                        });
                    });
            });
    }

    /// The explicit "are you sure?" step for every install, update and reinstall action.
    pub(super) fn install_dialog(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let Some(action) = self.install_confirm.clone() else {
            return;
        };
        let Action::Install(ids) = &action else {
            self.install_confirm = None;
            return;
        };
        let Some(catalog) = self.catalog.clone() else {
            self.install_confirm = None;
            return;
        };
        let suites: Vec<Suite> = ids
            .iter()
            .filter_map(|id| catalog.suite(id).cloned())
            .collect();
        if suites.is_empty() || suites.len() != ids.len() {
            self.install_confirm = None;
            return;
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

        let title = install_heading(verb, &suites);
        let confirm_label = install_confirm_label(verb, &suites);
        let dark = ctx.theme() == egui::Theme::Dark;
        let pal = Palette::for_dark(dark);
        let emblems: Vec<Option<egui::TextureHandle>> = suites
            .iter()
            .map(|suite| {
                self.emblems
                    .get(&(suite.id.clone(), dark))
                    .and_then(Clone::clone)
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

        let modal = egui::Modal::new(egui::Id::unique("install-confirm"))
            .frame(ui::modal_frame(&pal))
            .backdrop_color(ui::modal_backdrop(&pal))
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.spacing_mut().item_spacing.y = 0.0;

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let (tile, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(tile, CornerRadius::same(12), pal.accent_soft);
                    painter.rect_stroke(
                        tile,
                        CornerRadius::same(12),
                        Stroke::new(1.0, pal.accent_border),
                        StrokeKind::Inside,
                    );
                    ui::paint_icon(painter, tile.shrink(13.0), Icon::Download, pal.accent_text);

                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        ui.add(Label::new(ui::tracked(
                            verb.eyebrow(),
                            10.5,
                            Weight::Semibold,
                            pal.accent_text,
                            1.1,
                        )));
                        ui.add_space(3.0);
                        ui.add(Label::new(ui::text(
                            title.clone(),
                            24.0,
                            Weight::Semibold,
                            pal.text,
                        )));
                    });
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        let close =
                            ui::icon_button(ui, &pal, Icon::Close, true, "Close install prompt");
                        if ui::clicked(ui, &close) {
                            actions.push(UiAction::InstallCancelled);
                        }
                    });
                });
                ui.add_space(15.0);
                ui.add(
                    Label::new(ui::text(description, 14.0, Weight::Regular, pal.text_muted)).wrap(),
                );
                ui.add_space(6.0);
                ui.add(Label::new(ui::text(details, 13.0, Weight::Regular, pal.text_muted)).wrap());
                ui.add_space(16.0);

                egui::Frame::new()
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (index, (suite, emblem)) in
                            suites.iter().zip(emblems.iter()).enumerate()
                        {
                            if index > 0 {
                                ui.add_space(4.0);
                                ui::rule(ui, pal.line);
                                ui.add_space(4.0);
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                                if let Some(texture) = emblem {
                                    let size = texture.size_vec2()
                                        * (30.0 / texture.size_vec2().x.max(1.0));
                                    egui::Image::from_texture((texture.id(), size))
                                        .fit_to_exact_size(Vec2::splat(30.0))
                                        .corner_radius(7.0)
                                        .paint_at(ui, rect);
                                } else {
                                    let painter = ui.painter();
                                    painter.rect_filled(
                                        rect,
                                        CornerRadius::same(7),
                                        pal.surface_hover,
                                    );
                                    painter.text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        suite.name.chars().next().unwrap_or('?'),
                                        Weight::Semibold.font(13.0),
                                        pal.text,
                                    );
                                }
                                ui.label(ui::text(
                                    suite.name.clone(),
                                    13.0,
                                    Weight::Semibold,
                                    pal.text,
                                ));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let count = suite.plugins_for(platform).count();
                                    ui.label(ui::text(
                                        plural(count, "plug-in", "plug-ins"),
                                        11.5,
                                        Weight::Regular,
                                        pal.text_faint,
                                    ));
                                });
                            });
                        }
                    });

                ui.add_space(13.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    ui::paint_icon(ui.painter(), rect, Icon::Folder, pal.text_faint);
                    ui.add(
                        Label::new(ui::text(location, 12.0, Weight::Regular, pal.text_muted))
                            .wrap(),
                    );
                });
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    ui::paint_led(ui.painter(), rect.center(), pal.green, pal.green_halo, 2.5);
                    ui.label(ui::text(
                        "Downloads are SHA-256 verified before anything is installed.",
                        12.0,
                        Weight::Regular,
                        pal.text_muted,
                    ));
                });

                ui.add_space(20.0);
                ui::rule(ui, pal.line);
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.label(ui::text(
                        "Nothing downloads until you confirm.",
                        12.0,
                        Weight::Regular,
                        pal.text_faint,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let confirm = ui::button(
                            ui,
                            &pal,
                            &confirm_label,
                            Some(Icon::Download),
                            ButtonKind::Primary,
                            true,
                        );
                        if ui::clicked(ui, &confirm) {
                            actions.push(UiAction::InstallConfirmed(action.clone()));
                        }
                        ui.add_space(7.0);
                        let cancel = ui::button(ui, &pal, "Cancel", None, ButtonKind::Ghost, true);
                        if ui::clicked(ui, &cancel) {
                            actions.push(UiAction::InstallCancelled);
                        }
                    });
                });
            });
        if modal.should_close() {
            actions.push(UiAction::InstallCancelled);
        }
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

fn install_heading(verb: InstallVerb, suites: &[Suite]) -> String {
    if suites.len() == 1 {
        format!("{} {}?", verb.word(), suites[0].name)
    } else {
        format!("{} {} suites?", verb.word(), suites.len())
    }
}

fn install_confirm_label(verb: InstallVerb, suites: &[Suite]) -> String {
    if suites.len() == 1 {
        format!("{} {}", verb.word(), suites[0].name)
    } else {
        format!("{} {} suites", verb.word(), suites.len())
    }
}

fn build_buttons(
    app: &InstallerApp,
    suite: &Suite,
    status: &SuiteStatus,
    new_dirs: Option<&InstallDirs>,
    idle: bool,
    can_uninstall: bool,
    has_saved_files: bool,
) -> Vec<HeaderButton> {
    let mut buttons = Vec::new();
    if !can_uninstall && has_saved_files && !matches!(status, SuiteStatus::Unavailable) {
        buttons.push(HeaderButton {
            label: "Saved files…".to_owned(),
            icon: None,
            kind: ButtonKind::Ghost,
            enabled: idle,
            action: UiAction::ConfirmRemove(suite.id.clone()),
        });
    }
    if let Some(inst) = app.installed.suites.get(&suite.id)
        && let Some(new_dirs) = new_dirs
    {
        let guides = inst.dirs_or(new_dirs).guides.join(&suite.name);
        if guides.is_dir() {
            buttons.push(HeaderButton {
                label: "User guides".to_owned(),
                icon: Some(Icon::Guides),
                kind: ButtonKind::Quiet,
                enabled: idle,
                action: UiAction::Open(guides),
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
        buttons.push(HeaderButton {
            label: label.to_owned(),
            icon: Some(Icon::Download),
            kind: if primary {
                ButtonKind::Primary
            } else {
                ButtonKind::Quiet
            },
            enabled: idle,
            action: UiAction::Run(Action::Install(vec![suite.id.clone()])),
        });
    }
    buttons.push(HeaderButton {
        label: "Uninstall".to_owned(),
        icon: Some(Icon::Trash),
        kind: ButtonKind::Quiet,
        enabled: idle && can_uninstall,
        action: UiAction::ConfirmRemove(suite.id.clone()),
    });
    buttons
}

fn short_status(status: &SuiteStatus) -> (&'static str, SuiteTone) {
    match status {
        SuiteStatus::Unavailable => ("Unavailable", SuiteTone::Error),
        SuiteStatus::NotInstalled => ("New", SuiteTone::Accent),
        SuiteStatus::FoundOnDisk => ("Installed", SuiteTone::Green),
        SuiteStatus::UpToDate { .. } => ("Up to date", SuiteTone::Green),
        SuiteStatus::UpdateAvailable { .. } => ("Update available", SuiteTone::Accent),
        SuiteStatus::Missing { .. } => ("Files missing", SuiteTone::Error),
    }
}

/// The open install-folder drawer takes a quarter of the window, with a floor that keeps all
/// three folder rows readable at the minimum supported window height.
fn expanded_folders_height(window_height: f32) -> f32 {
    (window_height * 0.25).max(190.0)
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
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};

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
            selected_suite: None,
            selected_plugins: HashMap::new(),
            plugin_query: String::new(),
            previews: PreviewCache::new(),
            scroll_plugin_into_view: false,
            focus_plugin: None,
            search_was_focused: false,
            folders_open: false,
        };
        app.ensure_selection();
        app
    }

    fn harness(app: InstallerApp) -> Harness<'static, InstallerApp> {
        Harness::builder()
            .with_size(Vec2::new(1400.0, 860.0))
            .with_max_steps(256)
            .with_context_setup(|ctx| {
                ui::configure(ctx);
                ctx.set_theme(egui::ThemePreference::Dark);
            })
            .build_ui_state(
                |ui, app| {
                    app.previews.poll(ui.ctx());
                    let mut actions = Vec::new();
                    let _ = app.rack_ui(ui, &mut actions);
                    app.modals(ui.ctx(), &mut actions);
                    for action in actions {
                        match action {
                            UiAction::SetTheme(mode) => app.set_theme(ui.ctx(), mode),
                            UiAction::DismissSettingsError => app.settings_error = None,
                            UiAction::Run(action) if matches!(action, Action::Install(_)) => {
                                app.install_confirm = Some(action);
                                ui.ctx().request_repaint();
                            }
                            UiAction::InstallConfirmed(_) | UiAction::InstallCancelled => {
                                app.install_confirm = None;
                                ui.ctx().request_repaint();
                            }
                            _ => {}
                        }
                    }
                },
                app,
            )
    }

    #[test]
    fn the_open_folder_drawer_is_sized_to_the_window() {
        assert_eq!(expanded_folders_height(860.0), 215.0);
        assert_eq!(expanded_folders_height(1040.0), 260.0);
        // At the minimum window height the floor keeps all three folder rows visible.
        assert_eq!(expanded_folders_height(680.0), 190.0);
    }

    #[test]
    fn dates_are_rendered_as_day_month_year() {
        assert_eq!(pretty_date("2026-12-25T09:30:00Z"), "25 Dec 2026");
        assert_eq!(pretty_date("2026-01-05"), "5 Jan 2026");
        assert_eq!(pretty_date("not-a-date"), "not-a-date");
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
                .query_by_role_and_label(Role::Button, "Dismiss error")
                .is_some()
        );
        harness
            .get_by_role_and_label(Role::Button, "Dismiss error")
            .click();
        harness.run();
        assert!(harness.state().settings_error.is_none());
        assert!(
            harness
                .query_by_role_and_label(Role::Button, "Dismiss error")
                .is_none()
        );
    }

    #[test]
    fn suite_and_plugin_selection_update_the_browser() {
        let mut harness = harness(test_app());
        harness.run();
        assert_eq!(harness.state().selected_suite.as_deref(), Some("breakers"));
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("breakers")
                .map(String::as_str),
            Some("C-FET 76")
        );

        harness
            .get_by_role_and_label(Role::Button, "Nucleon Audio")
            .click();
        harness.run();
        assert_eq!(harness.state().selected_suite.as_deref(), Some("nucleon"));
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("nucleon")
                .map(String::as_str),
            Some("Exosphere")
        );

        harness
            .get_by_role_and_label(Role::Button, "Shellac")
            .click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("nucleon")
                .map(String::as_str),
            Some("Shellac")
        );
    }

    #[test]
    fn search_filters_the_list_auto_selects_and_has_an_empty_state() {
        let mut harness = harness(test_app());
        harness.run();
        harness.get_by_role(Role::TextInput).click();
        harness.run();
        harness.get_by_role(Role::TextInput).type_text("reverb");
        harness.run();
        assert_eq!(harness.state().plugin_query, "reverb");
        let suite = harness
            .state()
            .catalog
            .as_ref()
            .unwrap()
            .suite("breakers")
            .unwrap();
        let visible = harness.state().visible_plugins(suite);
        assert!(!visible.is_empty());
        assert!(visible.len() < 37);
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("breakers")
                .map(String::as_str),
            Some(visible[0].name.as_str())
        );

        harness.key_press(Key::Escape);
        harness.run();
        assert!(harness.state().plugin_query.is_empty());
        harness.get_by_role(Role::TextInput).click();
        harness.run();
        harness.get_by_role(Role::TextInput).type_text("zzzz");
        harness.run();
        let suite = harness
            .state()
            .catalog
            .as_ref()
            .unwrap()
            .suite("breakers")
            .unwrap();
        assert!(harness.state().visible_plugins(suite).is_empty());
    }

    #[test]
    fn arrow_keys_move_through_the_visible_plugins() {
        let mut harness = harness(test_app());
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "C-Bus 4000G")
            .click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("breakers")
                .map(String::as_str),
            Some("C-Bus 4000G")
        );
        harness.key_press(Key::ArrowDown);
        harness.run();
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("breakers")
                .map(String::as_str),
            Some("C-FET 76")
        );
        harness.key_press(Key::ArrowUp);
        harness.run();
        assert_eq!(
            harness
                .state()
                .selected_plugins
                .get("breakers")
                .map(String::as_str),
            Some("C-Bus 4000G")
        );
    }

    #[test]
    fn install_folders_can_be_disclosed_and_collapsed() {
        let mut harness = harness(test_app());
        harness.run();
        assert!(!harness.state().folders_open);
        harness
            .get_by_role_and_label(Role::Button, "Install folders")
            .click();
        harness.run();
        assert!(harness.state().folders_open);
        harness
            .get_by_role_and_label(Role::Button, "Install folders")
            .click();
        harness.run();
        assert!(!harness.state().folders_open);
    }

    #[test]
    fn install_actions_open_a_confirmation_before_starting_any_job() {
        let mut harness = harness(test_app());
        harness.run();
        assert!(harness.state().job.is_none());

        harness
            .get_by_role_and_label(Role::Button, "Install all new")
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
                .query_by_role_and_label(Role::Button, "Install 6 suites")
                .is_some()
        );

        harness.key_press(Key::Escape);
        harness.run();
        assert!(harness.state().install_confirm.is_none());
        assert!(harness.state().job.is_none());

        harness
            .get_by_role_and_label(Role::Button, "Install suite")
            .click();
        harness.run();
        assert!(matches!(
            &harness.state().install_confirm,
            Some(Action::Install(ids)) if ids == &vec!["breakers".to_owned()]
        ));
        assert!(
            harness
                .query_by_role_and_label(Role::Button, "Install Breakers Audio")
                .is_some()
        );
        assert!(harness.state().job.is_none());

        harness
            .get_by_role_and_label(Role::Button, "Cancel")
            .click();
        harness.run();
        assert!(harness.state().install_confirm.is_none());
        assert!(harness.state().job.is_none());
    }

    #[test]
    fn theme_and_install_controls_emit_the_existing_actions() {
        struct ActionState {
            app: InstallerApp,
            actions: Vec<UiAction>,
        }

        let preferences = tempfile::tempdir().unwrap();
        let mut app = test_app();
        app.preferences_dir = Ok(preferences.path().to_path_buf());
        let mut harness = Harness::builder()
            .with_size(Vec2::new(1400.0, 860.0))
            .with_max_steps(256)
            .with_context_setup(|ctx| {
                ui::configure(ctx);
                ctx.set_theme(egui::ThemePreference::Dark);
            })
            .build_ui_state(
                |ui, state| {
                    state.app.previews.poll(ui.ctx());
                    let mut frame_actions = Vec::new();
                    let _ = state.app.rack_ui(ui, &mut frame_actions);
                    state.app.modals(ui.ctx(), &mut frame_actions);
                    for action in frame_actions {
                        match &action {
                            UiAction::SetTheme(mode) => state.app.set_theme(ui.ctx(), *mode),
                            UiAction::Run(action @ Action::Install(_)) => {
                                state.app.install_confirm = Some(action.clone());
                                ui.ctx().request_repaint();
                            }
                            UiAction::InstallConfirmed(_) | UiAction::InstallCancelled => {
                                state.app.install_confirm = None;
                                ui.ctx().request_repaint();
                            }
                            _ => {}
                        }
                        state.actions.push(action);
                    }
                },
                ActionState {
                    app,
                    actions: Vec::new(),
                },
            );
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "Install all new")
            .click();
        harness.run();
        assert!(harness.state().actions.iter().any(|action| {
            matches!(
                action,
                UiAction::Run(Action::Install(ids))
                    if ids.len() == 6 && ids.iter().any(|id| id == "breakers")
            )
        }));
        harness
            .get_by_role_and_label(Role::Button, "Install 6 suites")
            .click();
        harness.run();
        assert!(harness.state().actions.iter().any(|action| {
            matches!(
                action,
                UiAction::InstallConfirmed(Action::Install(ids))
                    if ids.len() == 6 && ids.iter().any(|id| id == "breakers")
            )
        }));
        assert!(harness.state().app.install_confirm.is_none());

        harness
            .get_by_role_and_label(Role::Button, "Switch to light theme")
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
                .actions
                .iter()
                .any(|action| { matches!(action, UiAction::SetTheme(ThemeMode::Light)) })
        );
    }
}
