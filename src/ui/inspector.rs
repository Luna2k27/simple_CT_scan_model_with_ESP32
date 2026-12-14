use egui::{Frame, Margin, RichText, Stroke};

use crate::core::module_interface::ModuleContext;
use crate::core::module_registry::ModuleRegistry;
use crate::ui::theme::ThemePalette;

/// Right-hand context-sensitive Inspector Panel displaying settings and object metadata
/// for the currently active module.
pub fn render_inspector(
    egui_ctx: &egui::Context,
    registry: &mut ModuleRegistry,
    ctx: &mut ModuleContext<'_>,
) {
    if !ctx.state.inspector_open {
        return;
    }

    let p = ThemePalette::for_mode(ctx.state.theme);
    let frame = Frame::new()
        .fill(p.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(Margin::same(14));

    egui::SidePanel::right("inspector_panel")
        .resizable(true)
        .default_width(272.0)
        .min_width(220.0)
        .max_width(380.0)
        .frame(frame)
        .show(egui_ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("INSPECTOR")
                        .size(11.0)
                        .strong()
                        .color(p.text_secondary),
                );
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(8.0);

            let active_id = ctx.state.active_module_id.clone();
            if let Some(module) = registry.get_mut(&active_id) {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        module.inspector_ui(ui, ctx);
                    });
            } else {
                ui.label(
                    RichText::new("No active module selected.")
                        .small()
                        .color(p.text_secondary),
                );
            }
        });
}
