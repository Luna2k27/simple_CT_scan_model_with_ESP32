use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::ModuleCategory;
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::components::viewport_frame::viewport_frame;
use crate::ui::theme::ThemeColors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceholderLayout {
    StandardCard,
    Viewport,
}

/// Reusable placeholder module for planned pipeline stages and tools.
/// Keeps every navigation view independent without duplicating layout boilerplate.
pub struct PlaceholderModule {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub category: ModuleCategory,
    pub description: &'static str,
    pub empty_title: &'static str,
    pub empty_subtitle: &'static str,
    pub planned_capabilities: &'static [&'static str],
    pub layout: PlaceholderLayout,
}

impl AppModule for PlaceholderModule {
    fn id(&self) -> &str {
        self.id
    }

    fn title(&self) -> &str {
        self.title
    }

    fn icon(&self) -> &str {
        self.icon
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(self.category)
    }

    fn description(&self) -> &str {
        self.description
    }

    fn is_placeholder(&self) -> bool {
        true
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Placeholder
    }

    fn ui(&mut self, ui: &mut egui::Ui, _ctx: &mut ModuleContext<'_>) {
        panel_header(
            ui,
            self.title,
            self.description,
            Some(("Placeholder", BadgeTone::Neutral)),
        );

        match self.layout {
            PlaceholderLayout::Viewport => {
                viewport_frame(
                    ui,
                    360.0,
                    |ui| {
                        ui.add_enabled(false, egui::Button::new("Run Stage"));
                        ui.add_enabled(false, egui::Button::new("Reset View"));
                        ui.label(
                            RichText::new("Stage controls will activate when pipeline data is available.")
                                .small()
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                    },
                    self.empty_title,
                    self.empty_subtitle,
                );
            }
            PlaceholderLayout::StandardCard => {
                empty_state(ui, self.icon, self.empty_title, self.empty_subtitle);
            }
        }

        if !self.planned_capabilities.is_empty() {
            ui.add_space(14.0);
            egui::Frame::new()
                .fill(ThemeColors::BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Planned Capabilities")
                            .size(13.0)
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    for cap in self.planned_capabilities {
                        ui.label(
                            RichText::new(format!("• {cap}"))
                                .size(12.5)
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                    }
                });
        }
    }
}
