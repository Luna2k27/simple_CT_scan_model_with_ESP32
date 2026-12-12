use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Visuals};

pub struct ThemeColors;

impl ThemeColors {
    pub const BG_MAIN: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
    pub const BG_SIDEBAR: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
    pub const BG_SECONDARY: Color32 = Color32::from_rgb(0xF1, 0xF5, 0xF9);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0x1E, 0x29, 0x3B);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);
    pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0xEF, 0xF6, 0xFF);
    pub const BORDER: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xF0);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
    pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(0xF0, 0xFD, 0xF4);
    pub const WARNING: Color32 = Color32::from_rgb(0xD9, 0x77, 0x06);
    pub const WARNING_SOFT: Color32 = Color32::from_rgb(0xFF, 0xFB, 0xEB);
    pub const ERROR: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
    pub const ERROR_SOFT: Color32 = Color32::from_rgb(0xFE, 0xF2, 0xF2);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    let mut visuals = Visuals::light();
    visuals.panel_fill = ThemeColors::BG_MAIN;
    visuals.window_fill = ThemeColors::BG_MAIN;
    visuals.extreme_bg_color = ThemeColors::BG_SECONDARY;
    visuals.faint_bg_color = ThemeColors::BG_SIDEBAR;
    visuals.code_bg_color = ThemeColors::BG_SECONDARY;

    visuals.override_text_color = Some(ThemeColors::TEXT_PRIMARY);
    visuals.hyperlink_color = ThemeColors::ACCENT;
    visuals.warn_fg_color = ThemeColors::WARNING;
    visuals.error_fg_color = ThemeColors::ERROR;

    visuals.selection.bg_fill = ThemeColors::ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ThemeColors::ACCENT);

    let radius = CornerRadius::same(4);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = radius;
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(18),
    };
    visuals.window_stroke = Stroke::new(1.0_f32, ThemeColors::BORDER);

    visuals.widgets.noninteractive.bg_fill = ThemeColors::BG_MAIN;
    visuals.widgets.noninteractive.weak_bg_fill = ThemeColors::BG_SIDEBAR;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, ThemeColors::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, ThemeColors::TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = ThemeColors::BG_SECONDARY;
    visuals.widgets.inactive.weak_bg_fill = ThemeColors::BG_SECONDARY;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, ThemeColors::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, ThemeColors::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = ThemeColors::BG_SIDEBAR;
    visuals.widgets.hovered.weak_bg_fill = ThemeColors::BG_SECONDARY;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ThemeColors::ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, ThemeColors::TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = ThemeColors::ACCENT_SOFT;
    visuals.widgets.active.weak_bg_fill = ThemeColors::ACCENT_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, ThemeColors::ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, ThemeColors::ACCENT);
    visuals.widgets.active.corner_radius = radius;

    visuals.widgets.open.bg_fill = ThemeColors::BG_SECONDARY;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ThemeColors::ACCENT);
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
