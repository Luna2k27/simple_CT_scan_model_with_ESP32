use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::ui::theme::ThemePalette;

#[allow(dead_code)]
pub fn error_state(ui: &mut egui::Ui, title: &str, message: &str) {
    let p = ThemePalette::from_ui(ui);
    egui::Frame::new()
        .fill(p.error_soft)
        .stroke(Stroke::new(1.0_f32, p.error))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().color(p.error));
            ui.add_space(4.0);
            ui.label(RichText::new(message).size(12.5).color(p.text_primary));
        });
}
