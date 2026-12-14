use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Visuals};

use crate::core::app_state::ThemeMode;

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub bg_main: Color32,
    pub bg_sidebar: Color32,
    pub bg_secondary: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub border: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub error: Color32,
    pub error_soft: Color32,
}

impl ThemePalette {
    pub const LIGHT: Self = Self {
        is_dark: false,
        bg_main: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        bg_sidebar: Color32::from_rgb(0xF8, 0xFA, 0xFC),
        bg_secondary: Color32::from_rgb(0xF1, 0xF5, 0xF9),
        text_primary: Color32::from_rgb(0x1E, 0x29, 0x3B),
        text_secondary: Color32::from_rgb(0x64, 0x74, 0x8B),
        accent: Color32::from_rgb(0x25, 0x63, 0xEB),
        accent_soft: Color32::from_rgb(0xEF, 0xF6, 0xFF),
        border: Color32::from_rgb(0xE2, 0xE8, 0xF0),
        success: Color32::from_rgb(0x16, 0xA3, 0x4A),
        success_soft: Color32::from_rgb(0xF0, 0xFD, 0xF4),
        warning: Color32::from_rgb(0xD9, 0x77, 0x06),
        warning_soft: Color32::from_rgb(0xFF, 0xFB, 0xEB),
        error: Color32::from_rgb(0xDC, 0x26, 0x26),
        error_soft: Color32::from_rgb(0xFE, 0xF2, 0xF2),
    };

    pub const DARK: Self = Self {
        is_dark: true,
        bg_main: Color32::from_rgb(0x0F, 0x17, 0x2A),
        bg_sidebar: Color32::from_rgb(0x14, 0x1E, 0x33),
        bg_secondary: Color32::from_rgb(0x1E, 0x29, 0x3B),
        text_primary: Color32::from_rgb(0xF1, 0xF5, 0xF9),
        text_secondary: Color32::from_rgb(0x94, 0xA3, 0xB8),
        accent: Color32::from_rgb(0x3B, 0x82, 0xF6),
        accent_soft: Color32::from_rgb(0x17, 0x25, 0x54),
        border: Color32::from_rgb(0x33, 0x41, 0x55),
        success: Color32::from_rgb(0x22, 0xC5, 0x5E),
        success_soft: Color32::from_rgb(0x05, 0x2E, 0x16),
        warning: Color32::from_rgb(0xF5, 0x9E, 0x0B),
        warning_soft: Color32::from_rgb(0x45, 0x1A, 0x03),
        error: Color32::from_rgb(0xEF, 0x44, 0x44),
        error_soft: Color32::from_rgb(0x45, 0x0A, 0x0A),
    };

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::LIGHT,
            ThemeMode::Dark => Self::DARK,
        }
    }

    pub fn from_ui(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = ThemePalette::for_mode(mode);
    let mut style = (*ctx.style()).clone();

    let mut visuals = if p.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_main;
    visuals.window_fill = p.bg_main;
    visuals.extreme_bg_color = p.bg_secondary;
    visuals.faint_bg_color = p.bg_sidebar;
    visuals.code_bg_color = p.bg_secondary;

    visuals.override_text_color = Some(p.text_primary);
    visuals.hyperlink_color = p.accent;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.error;

    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    let radius = CornerRadius::same(5);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = radius;
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_dark { 80 } else { 20 }),
    };
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);

    visuals.widgets.noninteractive.bg_fill = p.bg_main;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_sidebar;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = p.bg_secondary;
    visuals.widgets.inactive.weak_bg_fill = p.bg_secondary;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = p.bg_sidebar;
    visuals.widgets.hovered.weak_bg_fill = p.bg_secondary;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, p.accent);
    visuals.widgets.active.corner_radius = radius;

    visuals.widgets.open.bg_fill = p.bg_secondary;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.open.corner_radius = radius;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(12);
    style.spacing.indent = 16.0;

    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(18.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );

    ctx.set_style(style);
}
