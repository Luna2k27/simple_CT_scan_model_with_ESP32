use std::path::Path;

use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::config::{AppConfig, DEFAULT_CONFIG_PATH};
use crate::core::events::{AppEvent, NotificationLevel};
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::theme::ThemeColors;

#[derive(Default)]
pub struct SettingsModule {
    draft: Option<AppConfig>,
    status_message: Option<(bool, String)>,
}

impl AppModule for SettingsModule {
    fn id(&self) -> &str {
        module_ids::SETTINGS
    }

    fn title(&self) -> &str {
        "Settings"
    }

    fn icon(&self) -> &str {
        "settings"
    }

    fn category(&self) -> Option<ModuleCategory> {
        None
    }

    fn description(&self) -> &str {
        "Configure workspace preferences, hardware defaults, logging, and data directories."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_activate(&mut self, ctx: &mut ModuleContext<'_>) {
        self.draft = Some(ctx.state.config.clone());
        self.status_message = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        panel_header(
            ui,
            "Application Settings",
            self.description(),
            Some(("TOML Config", BadgeTone::Neutral)),
        );

        let draft = self
            .draft
            .get_or_insert_with(|| ctx.state.config.clone());

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Workspace & UI").strong());
                ui.add_space(6.0);
                egui::Grid::new("settings_ui_grid")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Workspace Name:");
                        ui.text_edit_singleline(&mut draft.app.workspace_name);
                        ui.end_row();

                        ui.label("Default Startup Module:");
                        ui.text_edit_singleline(&mut draft.app.default_module);
                        ui.end_row();

                        ui.label("Collapse Sidebar by Default:");
                        ui.checkbox(&mut draft.app.sidebar_collapsed, "");
                        ui.end_row();

                        ui.label("Log Level:");
                        egui::ComboBox::from_id_salt("settings_log_level")
                            .selected_text(&draft.logging.level)
                            .show_ui(ui, |ui| {
                                for lvl in ["error", "warn", "info", "debug", "trace"] {
                                    ui.selectable_value(
                                        &mut draft.logging.level,
                                        lvl.to_string(),
                                        lvl,
                                    );
                                }
                            });
                        ui.end_row();
                    });

                ui.add_space(14.0);
                ui.label(RichText::new("Hardware Defaults").strong());
                ui.add_space(6.0);
                egui::Grid::new("settings_hw_grid")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Default Baud Rate:");
                        egui::ComboBox::from_id_salt("settings_baud")
                            .selected_text(format!("{}", draft.hardware.default_baud_rate))
                            .show_ui(ui, |ui| {
                                for rate in [9600, 57600, 115200, 250000, 921600] {
                                    ui.selectable_value(
                                        &mut draft.hardware.default_baud_rate,
                                        rate,
                                        format!("{rate}"),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("Connection Timeout (ms):");
                        ui.add(
                            egui::DragValue::new(&mut draft.hardware.connection_timeout_ms)
                                .range(200..=10000),
                        );
                        ui.end_row();
                    });
            });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Apply & Save to config/default.toml").clicked() {
                match draft.save_to_file(Path::new(DEFAULT_CONFIG_PATH)) {
                    Ok(()) => {
                        ctx.state.config = draft.clone();
                        ctx.events.publish(AppEvent::SettingsUpdated);
                        ctx.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Success,
                            message: format!("Settings saved to {DEFAULT_CONFIG_PATH}"),
                        });
                        self.status_message =
                            Some((true, format!("Saved to {DEFAULT_CONFIG_PATH}")));
                    }
                    Err(err) => {
                        let msg = err.user_message();
                        tracing::error!(error = %err, "Failed saving configuration");
                        self.status_message = Some((false, msg));
                    }
                }
            }

            if ui.button("Apply Only").clicked() {
                ctx.state.config = draft.clone();
                ctx.events.publish(AppEvent::SettingsUpdated);
                self.status_message = Some((true, "Applied settings for current session".into()));
            }

            if ui.button("Reset to Defaults").clicked() {
                *draft = AppConfig::default();
                self.status_message = Some((true, "Draft reset to defaults (not yet saved)".into()));
            }
        });

        if let Some((ok, msg)) = &self.status_message {
            ui.add_space(8.0);
            let color = if *ok {
                ThemeColors::SUCCESS
            } else {
                ThemeColors::ERROR
            };
            ui.label(RichText::new(msg).small().color(color));
        }
    }
}
