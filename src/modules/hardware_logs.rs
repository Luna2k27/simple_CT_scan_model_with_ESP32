use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::theme::ThemeColors;

#[derive(Default)]
pub struct HardwareLogsModule;

impl AppModule for HardwareLogsModule {
    fn id(&self) -> &str {
        module_ids::HARDWARE_LOGS
    }

    fn title(&self) -> &str {
        "Hardware Logs"
    }

    fn icon(&self) -> &str {
        "logs"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::Hardware)
    }

    fn description(&self) -> &str {
        "Structured audit log of hardware discovery, serial events, and connection errors."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let log_count = ctx.services.hardware.logs().len();
        panel_header(
            ui,
            self.title(),
            self.description(),
            Some((&format!("{log_count} entries"), BadgeTone::Neutral)),
        );

        ui.horizontal(|ui| {
            if ui.button("Clear Logs").clicked() {
                ctx.services.hardware.clear_logs();
            }
        });
        ui.add_space(10.0);

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let logs = ctx.services.hardware.logs();
                        if logs.is_empty() {
                            ui.label(
                                RichText::new("No hardware log entries recorded.")
                                    .color(ThemeColors::TEXT_SECONDARY),
                            );
                        } else {
                            for entry in logs {
                                let level_color = match entry.level.as_str() {
                                    "ERROR" => ThemeColors::ERROR,
                                    "WARN" => ThemeColors::WARNING,
                                    _ => ThemeColors::ACCENT,
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("#{:03}", entry.sequence))
                                            .monospace()
                                            .small()
                                            .color(ThemeColors::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(&entry.level)
                                            .monospace()
                                            .small()
                                            .strong()
                                            .color(level_color),
                                    );
                                    ui.label(
                                        RichText::new(format!("[{}]", entry.source))
                                            .monospace()
                                            .small()
                                            .color(ThemeColors::TEXT_SECONDARY),
                                    );
                                    ui.label(RichText::new(&entry.message).size(12.5));
                                });
                            }
                        }
                    });
            });
    }
}
