use egui::{CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::ui::components::vector_icon::paint_icon;
use crate::ui::theme::ThemeColors;

pub fn empty_state(
    ui: &mut egui::Ui,
    icon_key: &str,
    title: &str,
    subtitle: &str,
) {
    egui::Frame::new()
        .fill(ThemeColors::BG_SIDEBAR)
        .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(24))
        .show(ui, |ui| {
            ui.set_min_width(320.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                paint_icon(ui.painter(), rect, icon_key, ThemeColors::TEXT_SECONDARY);
                ui.add_space(8.0);
                ui.label(
                    RichText::new(title)
                        .size(15.0)
                        .strong()
                        .color(ThemeColors::TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(subtitle)
                        .size(12.5)
                        .color(ThemeColors::TEXT_SECONDARY),
                );
            });
        });
}
