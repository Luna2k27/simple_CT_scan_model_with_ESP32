use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::events::{AppEvent, NotificationLevel};
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemeColors;

#[derive(Default)]
pub struct DataManagerModule;

impl AppModule for DataManagerModule {
    fn id(&self) -> &str {
        module_ids::DATA_MANAGER
    }

    fn title(&self) -> &str {
        "Data Manager"
    }

    fn icon(&self) -> &str {
        "data_manager"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::CoreWorkspace)
    }

    fn description(&self) -> &str {
        "Manage workspace folders for raw scans, point clouds, reconstructed meshes, and projects."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        panel_header(
            ui,
            self.title(),
            self.description(),
            Some(("Storage Foundation", BadgeTone::Accent)),
        );

        ui.horizontal(|ui| {
            if ui.button("Ensure Workspace Directories").clicked() {
                match ctx.services.storage.ensure_directories(&ctx.state.config.paths) {
                    Ok(()) => {
                        ctx.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Success,
                            message: "Workspace data directories verified.".to_string(),
                        });
                    }
                    Err(err) => {
                        let msg = err.user_message();
                        tracing::error!(error = %err, "Failed to ensure workspace directories");
                        ctx.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Error,
                            message: msg,
                        });
                    }
                }
            }
        });

        ui.add_space(12.0);

        let summaries = ctx
            .services
            .storage
            .inspect_directories(&ctx.state.config.paths);

        for summary in summaries {
            egui::Frame::new()
                .fill(ThemeColors::BG_MAIN)
                .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(summary.label).strong());
                        ui.label(
                            RichText::new(summary.path.display().to_string())
                                .monospace()
                                .small()
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if summary.exists {
                                status_badge(
                                    ui,
                                    &format!("{} files", summary.item_count),
                                    BadgeTone::Neutral,
                                );
                            } else {
                                status_badge(ui, "Missing", BadgeTone::Warning);
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
    }
}
