use egui::{CornerRadius, Margin, Pos2, RichText, Stroke, Vec2};

use crate::ui::theme::ThemeColors;

/// Framed engineering viewport ready for 2D overlays, camera feeds, or wgpu 3D callbacks.
pub fn viewport_frame(
    ui: &mut egui::Ui,
    min_height: f32,
    toolbar: impl FnOnce(&mut egui::Ui),
    overlay_title: &str,
    overlay_subtitle: &str,
) {
    egui::Frame::new()
        .fill(ThemeColors::BG_MAIN)
        .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            // Top toolbar strip
            egui::Frame::new()
                .fill(ThemeColors::BG_SIDEBAR)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        toolbar(ui);
                    });
                });

            ui.separator();

            // Main canvas surface with subtle engineering grid
            let avail_w = ui.available_width().max(240.0);
            let avail_h = ui.available_height().max(min_height);
            let (rect, _resp) =
                ui.allocate_exact_size(Vec2::new(avail_w, avail_h), egui::Sense::hover());

            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, ThemeColors::BG_MAIN);

            let grid_step = 32.0;
            let grid_stroke = Stroke::new(1.0_f32, ThemeColors::BG_SECONDARY);
            let mut x = rect.left() + grid_step;
            while x < rect.right() {
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    grid_stroke,
                );
                x += grid_step;
            }
            let mut y = rect.top() + grid_step;
            while y < rect.bottom() {
                painter.line_segment(
                    [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                    grid_stroke,
                );
                y += grid_step;
            }

            // Center empty-viewport message
            let center_rect = egui::Rect::from_center_size(
                rect.center(),
                Vec2::new(340.0_f32.min(rect.width() - 24.0), 88.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(center_rect));
            child.vertical_centered(|ui| {
                ui.label(
                    RichText::new(overlay_title)
                        .size(15.0)
                        .strong()
                        .color(ThemeColors::TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(overlay_subtitle)
                        .size(12.5)
                        .color(ThemeColors::TEXT_SECONDARY),
                );
            });
        });
}
