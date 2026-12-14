use egui::{CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::ui::components::vector_icon::paint_icon;
use crate::ui::theme::ThemePalette;

pub fn empty_state(ui: &mut egui::Ui, icon_key: &str, title: &str, subtitle: &str) {
    let p = ThemePalette::from_ui(ui);
    egui::Frame::new()
        .fill(p.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(24))
        .show(ui, |ui| {
            ui.set_min_width(300.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                paint_icon(ui.painter(), rect, icon_key, p.text_secondary);
                ui.add_space(8.0);
                ui.label(
                    RichText::new(title)
                        .size(15.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(subtitle)
                        .size(12.5)
                        .color(p.text_secondary),
                );
            });
        });
}
