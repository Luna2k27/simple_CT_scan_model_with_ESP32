use egui::{Color32, CornerRadius, Margin, RichText, Stroke};

use crate::ui::theme::ThemeColors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Error,
}

pub fn status_badge(ui: &mut egui::Ui, label: &str, tone: BadgeTone) {
    let (bg, border, fg) = match tone {
        BadgeTone::Neutral => (
            ThemeColors::BG_SECONDARY,
            ThemeColors::BORDER,
            ThemeColors::TEXT_SECONDARY,
        ),
        BadgeTone::Accent => (
            ThemeColors::ACCENT_SOFT,
            Color32::from_rgb(0xBF, 0xDB, 0xFE),
            ThemeColors::ACCENT,
        ),
        BadgeTone::Success => (
            ThemeColors::SUCCESS_SOFT,
            Color32::from_rgb(0xBB, 0xF7, 0xD0),
            ThemeColors::SUCCESS,
        ),
        BadgeTone::Warning => (
            ThemeColors::WARNING_SOFT,
            Color32::from_rgb(0xFD, 0xE6, 0x8A),
            ThemeColors::WARNING,
        ),
        BadgeTone::Error => (
            ThemeColors::ERROR_SOFT,
            Color32::from_rgb(0xFE, 0xCA, 0xCA),
            ThemeColors::ERROR,
        ),
    };

    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(label).small().strong().color(fg));
        });
}
