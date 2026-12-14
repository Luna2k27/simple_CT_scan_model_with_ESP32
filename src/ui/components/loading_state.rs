use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::ui::theme::ThemePalette;

#[allow(dead_code)]
pub fn loading_state(ui: &mut egui::Ui, label: &str, progress: Option<f32>) {
    let p = ThemePalette::from_ui(ui);
    egui::Frame::new()
        .fill(p.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).strong().color(p.text_primary));
                    if let Some(val) = progress {
                        ui.add(egui::ProgressBar::new(val.clamp(0.0, 1.0)).desired_height(6.0));
                    } else {
                        ui.label(
                            RichText::new("Processing (indeterminate duration)...")
                                .small()
                                .color(p.text_secondary),
                        );
                    }
                });
            });
        });
}
