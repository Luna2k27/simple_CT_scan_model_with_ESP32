use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemeColors;

#[derive(Default)]
pub struct PluginManagerModule;

impl AppModule for PluginManagerModule {
    fn id(&self) -> &str {
        module_ids::PLUGIN_MANAGER
    }

    fn title(&self) -> &str {
        "Plugin Manager"
    }

    fn icon(&self) -> &str {
        "plugins"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::AdvancedTools)
    }

    fn description(&self) -> &str {
        "Inspect registered internal modules and extension points prepared for future dynamic plugins."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let count = ctx.services.registered_modules.len();
        panel_header(
            ui,
            self.title(),
            self.description(),
            Some((&format!("{count} modules registered"), BadgeTone::Accent)),
        );

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.label(RichText::new("Extension Architecture (v0.1.0)").strong());
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Modules register against the trait-based ModuleRegistry using string IDs and decoupled AppEvent messages. Future versions can load external camera providers, laser detectors, reconstruction backends, and hardware controllers without modifying core.",
                    )
                    .size(12.5)
                    .color(ThemeColors::TEXT_SECONDARY),
                );
            });

        ui.add_space(12.0);
        ui.label(RichText::new("Registered Modules").strong());
        ui.add_space(6.0);

        for desc in &ctx.services.registered_modules {
            egui::Frame::new()
                .fill(ThemeColors::BG_MAIN)
                .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&desc.title).strong());
                        ui.label(
                            RichText::new(format!("({})", desc.id))
                                .monospace()
                                .small()
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                        if let Some(cat) = desc.category {
                            ui.label(
                                RichText::new(cat.label())
                                    .small()
                                    .color(ThemeColors::TEXT_SECONDARY),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("v{}", desc.version))
                                    .small()
                                    .color(ThemeColors::TEXT_SECONDARY),
                            );
                            let status_label = desc.status.label();
                            let tone = if desc.is_placeholder {
                                BadgeTone::Neutral
                            } else {
                                BadgeTone::Success
                            };
                            status_badge(ui, &status_label, tone);
                        });
                    });
                    ui.label(
                        RichText::new(&desc.description)
                            .small()
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                });
            ui.add_space(4.0);
        }
    }
}
