use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::events::{AppEvent, NotificationLevel};
use crate::core::module_interface::{AppModule, ModuleContext};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

#[derive(Default)]
pub struct ProjectManagerModule;

impl AppModule for ProjectManagerModule {
    fn id(&self) -> &str {
        module_ids::PROJECT_MANAGER
    }

    fn title(&self) -> &str {
        "Project Manager"
    }

    fn icon(&self) -> &str {
        "project"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::Primary
    }

    fn description(&self) -> &str {
        "Create, open, save, and organize 3DScannerProject datasets, scans, and exports."
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        panel_header(
            ui,
            self.title(),
            self.description(),
            Some(("Milestone 6 Target", BadgeTone::Neutral)),
        );

        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(false, egui::Button::new("New Project"));
            ui.add_enabled(false, egui::Button::new("Open Project"));
            if ui.button("Save Project").clicked() {
                ctx.events.publish(AppEvent::SaveCurrentProjectRequested);
            }
            ui.add_enabled(false, egui::Button::new("Save As"));
            ui.add_enabled(false, egui::Button::new("Rename"));
            if ui.button("Ensure Data Directories").clicked() {
                match ctx.subsystems.storage.ensure_directories(&ctx.state.config.paths) {
                    Ok(()) => ctx.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Success,
                        message: "Workspace data directories verified.".to_string(),
                    }),
                    Err(err) => ctx.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Error,
                        message: err.user_message(),
                    }),
                }
            }
        });

        ui.add_space(12.0);
        ui.label(RichText::new("Workspace Storage Folders").strong());
        ui.add_space(6.0);

        for summary in ctx
            .subsystems
            .storage
            .inspect_directories(&ctx.state.config.paths)
        {
            egui::Frame::new()
                .fill(p.bg_main)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(summary.label).strong());
                        ui.label(
                            RichText::new(summary.path.display().to_string())
                                .monospace()
                                .small()
                                .color(p.text_secondary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if summary.exists {
                                status_badge(
                                    ui,
                                    &format!("{} items", summary.item_count),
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

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        ui.label(RichText::new("Active Project").strong());
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Name: {}", ctx.state.current_project.name))
                .small()
                .color(p.text_primary),
        );
        ui.label(
            RichText::new(format!(
                "Path: {}",
                ctx.state
                    .current_project
                    .path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "Unsaved draft".to_string())
            ))
            .small()
            .color(p.text_secondary),
        );
        ui.label(
            RichText::new(format!("Scans: {}", ctx.state.current_project.scan_count))
                .small()
                .color(p.text_secondary),
        );
    }
}
