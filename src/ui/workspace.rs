use egui::{CornerRadius, Frame, Margin, RichText, Stroke};

use crate::core::events::{AppEvent, NotificationLevel};
use crate::core::module_interface::ModuleContext;
use crate::core::module_registry::ModuleRegistry;
use crate::core::navigation::module_ids;
use crate::ui::components::empty_state::empty_state;
use crate::ui::theme::ThemeColors;

pub fn render_workspace(
    egui_ctx: &egui::Context,
    registry: &mut ModuleRegistry,
    ctx: &mut ModuleContext<'_>,
) {
    let frame = Frame::new()
        .fill(ThemeColors::BG_MAIN)
        .inner_margin(Margin::same(20));

    egui::CentralPanel::default().frame(frame).show(egui_ctx, |ui| {
        if let Some((level, message)) = ctx.state.banner.clone() {
            let (bg, border, fg) = match level {
                NotificationLevel::Info => (
                    ThemeColors::ACCENT_SOFT,
                    ThemeColors::ACCENT,
                    ThemeColors::ACCENT,
                ),
                NotificationLevel::Success => (
                    ThemeColors::SUCCESS_SOFT,
                    ThemeColors::SUCCESS,
                    ThemeColors::SUCCESS,
                ),
                NotificationLevel::Warning => (
                    ThemeColors::WARNING_SOFT,
                    ThemeColors::WARNING,
                    ThemeColors::WARNING,
                ),
                NotificationLevel::Error => (
                    ThemeColors::ERROR_SOFT,
                    ThemeColors::ERROR,
                    ThemeColors::ERROR,
                ),
            };

            Frame::new()
                .fill(bg)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(message).size(12.5).color(fg));
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.small_button("Dismiss").clicked() {
                                    ctx.state.banner = None;
                                }
                            },
                        );
                    });
                });
            ui.add_space(12.0);
        }

        let active_id = ctx.state.active_module_id.clone();
        if let Some(module) = registry.get_mut(&active_id) {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    module.ui(ui, ctx);
                });
        } else {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    empty_state(
                        ui,
                        "overview",
                        "Module Not Found",
                        &format!("No module registered with identifier '{active_id}'."),
                    );
                    ui.add_space(10.0);
                    if ui.button("Return to Overview").clicked() {
                        ctx.events
                            .publish(AppEvent::NavigateToModule(module_ids::OVERVIEW.to_string()));
                    }
                });
            });
        }
    });
}
