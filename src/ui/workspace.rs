use egui::{CornerRadius, Frame, Margin, RichText, Stroke};

use crate::core::events::{AppEvent, NotificationLevel};
use crate::core::module_interface::ModuleContext;
use crate::core::module_registry::ModuleRegistry;
use crate::core::navigation::module_ids;
use crate::ui::components::empty_state::empty_state;
use crate::ui::theme::ThemePalette;

pub fn render_workspace(
    egui_ctx: &egui::Context,
    registry: &mut ModuleRegistry,
    ctx: &mut ModuleContext<'_>,
) {
    let p = ThemePalette::for_mode(ctx.state.theme);
    let frame = Frame::new().fill(p.bg_main).inner_margin(Margin::same(20));

    egui::CentralPanel::default().frame(frame).show(egui_ctx, |ui| {
        if let Some((level, message)) = ctx.state.banner.clone() {
            let (bg, border, fg) = match level {
                NotificationLevel::Info => (p.accent_soft, p.accent, p.accent),
                NotificationLevel::Success => (p.success_soft, p.success, p.success),
                NotificationLevel::Warning => (p.warning_soft, p.warning, p.warning),
                NotificationLevel::Error => (p.error_soft, p.error, p.error),
            };

            Frame::new()
                .fill(bg)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(CornerRadius::same(5))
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
                        "workspace",
                        "Module Not Found",
                        &format!("No module registered with identifier '{active_id}'."),
                    );
                    ui.add_space(10.0);
                    if ui.button("Return to Workspace").clicked() {
                        ctx.events.publish(AppEvent::NavigateToModule(
                            module_ids::WORKSPACE.to_string(),
                        ));
                    }
                });
            });
        }
    });
}
