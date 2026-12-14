use std::path::Path;

use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::app_state::{ConfirmAction, ConfirmDialogState, ThemeMode};
use crate::core::config::{AppConfig, DEFAULT_CONFIG_PATH};
use crate::core::events::{AppEvent, NotificationLevel};
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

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

    fn section(&self) -> ModuleSection {
        ModuleSection::System
    }

    fn description(&self) -> &str {
        "Configure studio theme, isolated Python engine paths, logging, and hardware extension ports."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_activate(&mut self, ctx: &mut ModuleContext<'_>) {
        self.draft = Some(ctx.state.config.clone());
        self.status_message = None;
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut ModuleContext<'_>) {
        match event {
            AppEvent::ConfirmActionExecuted(ConfirmAction::ResetSettingsDraft) => {
                let fresh = AppConfig::default();
                self.draft = Some(fresh.clone());
                ctx.state.config = fresh;
                ctx.events
                    .publish(AppEvent::ThemeChanged(ThemeMode::from_str_lossy(
                        &ctx.state.config.app.theme,
                    )));
                self.status_message = Some((true, "Settings reset to defaults.".to_string()));
            }
            AppEvent::ThemeChanged(mode) => {
                if let Some(draft) = &mut self.draft {
                    draft.app.theme = mode.as_str().to_string();
                }
            }
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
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
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Appearance & Workspace").strong());
                ui.add_space(6.0);
                egui::Grid::new("settings_ui_grid")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Workspace Name:");
                        ui.text_edit_singleline(&mut draft.app.workspace_name);
                        ui.end_row();

                        ui.label("Theme:");
                        ui.horizontal(|ui| {
                            if ui
                                .radio_value(&mut draft.app.theme, "light".to_string(), "Light")
                                .clicked()
                            {
                                ctx.events.publish(AppEvent::ThemeChanged(ThemeMode::Light));
                            }
                            if ui
                                .radio_value(&mut draft.app.theme, "dark".to_string(), "Dark")
                                .clicked()
                            {
                                ctx.events.publish(AppEvent::ThemeChanged(ThemeMode::Dark));
                            }
                        });
                        ui.end_row();

                        ui.label("Collapse Sidebar by Default:");
                        ui.checkbox(&mut draft.app.sidebar_collapsed, "");
                        ui.end_row();

                        ui.label("Show Inspector by Default:");
                        ui.checkbox(&mut draft.app.inspector_open, "");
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
                ui.label(RichText::new("Python Computer Vision Engine").strong());
                ui.add_space(6.0);
                egui::Grid::new("settings_py_grid")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Virtual Environment Dir:");
                        ui.text_edit_singleline(&mut draft.python.venv_dir);
                        ui.end_row();

                        ui.label("Explicit Python Executable (optional):");
                        ui.text_edit_singleline(&mut draft.python.python_executable);
                        ui.end_row();

                        ui.label("Worker Module:");
                        ui.text_edit_singleline(&mut draft.python.worker_module);
                        ui.end_row();
                    });

                ui.add_space(14.0);
                ui.label(RichText::new("Future Hardware Extension (Serial)").strong());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Scan Serial Ports").clicked() {
                        if let Err(err) = ctx.subsystems.hardware.refresh_ports() {
                            ctx.state.push_log("ERROR", "Hardware", err.user_message());
                        }
                    }
                    let count = ctx.subsystems.hardware.discovered_ports.len();
                    status_badge(ui, &format!("{count} ports detected"), BadgeTone::Neutral);
                });
            });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Apply & Save to config/default.toml").clicked() {
                match draft.save_to_file(Path::new(DEFAULT_CONFIG_PATH)) {
                    Ok(()) => {
                        ctx.state.config = draft.clone();
                        ctx.events
                            .publish(AppEvent::ThemeChanged(ThemeMode::from_str_lossy(
                                &draft.app.theme,
                            )));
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

            if ui.button("Reset to Defaults").clicked() {
                ctx.state.confirm_dialog = Some(ConfirmDialogState {
                    title: "Reset Settings to Defaults?".to_string(),
                    message: "This will revert theme, Python engine, and workspace settings in memory to their factory defaults.".to_string(),
                    confirm_label: "Reset Settings".to_string(),
                    action: ConfirmAction::ResetSettingsDraft,
                });
            }
        });

        if let Some((ok, msg)) = &self.status_message {
            ui.add_space(8.0);
            let color = if *ok { p.success } else { p.error };
            ui.label(RichText::new(msg).small().color(color));
        }
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        ui.label(RichText::new("Configuration Info").strong());
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("File: {DEFAULT_CONFIG_PATH}"))
                .monospace()
                .small()
                .color(p.text_secondary),
        );
        ui.label(
            RichText::new(format!("Protocol: v{}", ctx.state.config.python.protocol_version))
                .small()
                .color(p.text_secondary),
        );

        if !ctx.subsystems.hardware.discovered_ports.is_empty() {
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Detected Serial Ports").strong());
            for port in &ctx.subsystems.hardware.discovered_ports {
                ui.label(
                    RichText::new(format!("{} ({})", port.name, port.port_type))
                        .monospace()
                        .small()
                        .color(p.text_secondary),
                );
            }
        }
    }
}
