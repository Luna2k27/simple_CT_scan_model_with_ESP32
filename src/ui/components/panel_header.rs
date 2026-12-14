use egui::RichText;

use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

pub fn panel_header(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    badge: Option<(&str, BadgeTone)>,
) {
    let p = ThemePalette::from_ui(ui);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(19.0)
                        .strong()
                        .color(p.text_primary),
                );
                if let Some((badge_text, tone)) = badge {
                    ui.add_space(6.0);
                    status_badge(ui, badge_text, tone);
                }
            });
            ui.label(
                RichText::new(description)
                    .size(13.0)
                    .color(p.text_secondary),
            );
        });
    });
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);
}
