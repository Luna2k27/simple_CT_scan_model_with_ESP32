use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::ui::theme::ThemePalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Error,
}

pub fn status_badge(ui: &mut egui::Ui, label: &str, tone: BadgeTone) {
    let p = ThemePalette::from_ui(ui);
    let (bg, border, fg) = match tone {
        BadgeTone::Neutral => (p.bg_secondary, p.border, p.text_secondary),
        BadgeTone::Accent => (p.accent_soft, p.accent, p.accent),
        BadgeTone::Success => (p.success_soft, p.success, p.success),
        BadgeTone::Warning => (p.warning_soft, p.warning, p.warning),
        BadgeTone::Error => (p.error_soft, p.error, p.error),
    };

    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(label).small().strong().color(fg));
        });
}
