use egui::{Color32, Pos2, Rect, Stroke, Vec2};

use crate::ui::theme::ThemeColors;

/// Draws crisp stroke-based engineering icons so navigation never relies on OS emoji fonts.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon_key: &str, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;

    match icon_key {
        "logo" => {
            let top = Pos2::new(c.x, c.y - r);
            let tr = Pos2::new(c.x + r * 0.9, c.y - r * 0.45);
            let br = Pos2::new(c.x + r * 0.9, c.y + r * 0.45);
            let bot = Pos2::new(c.x, c.y + r);
            let bl = Pos2::new(c.x - r * 0.9, c.y + r * 0.45);
            let tl = Pos2::new(c.x - r * 0.9, c.y - r * 0.45);
            let box_stroke = Stroke::new(1.5_f32, ThemeColors::TEXT_PRIMARY);
            painter.line_segment([top, tr], box_stroke);
            painter.line_segment([tr, br], box_stroke);
            painter.line_segment([br, bot], box_stroke);
            painter.line_segment([bot, bl], box_stroke);
            painter.line_segment([bl, tl], box_stroke);
            painter.line_segment([tl, top], box_stroke);
            painter.line_segment([tl, c], box_stroke);
            painter.line_segment([tr, c], box_stroke);
            painter.line_segment([c, bot], box_stroke);
            painter.line_segment(
                [Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)],
                Stroke::new(1.8_f32, ThemeColors::ACCENT),
            );
        }
        "menu" => {
            for offset in [-0.55, 0.0, 0.55] {
                let y = c.y + r * offset;
                painter.line_segment([Pos2::new(c.x - r * 0.8, y), Pos2::new(c.x + r * 0.8, y)], s);
            }
        }
        "overview" => {
            let half = r * 0.85;
            let gap = r * 0.18;
            let q = (half - gap) * 0.5;
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let center = Pos2::new(c.x + dx * (q + gap), c.y + dy * (q + gap));
                painter.rect_stroke(
                    Rect::from_center_size(center, Vec2::splat(q * 2.0)),
                    1.0,
                    s,
                    egui::StrokeKind::Middle,
                );
            }
        }
        "scanner" => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(r * 1.7)),
                2.0,
                s,
                egui::StrokeKind::Middle,
            );
            painter.line_segment(
                [Pos2::new(c.x - r * 0.9, c.y), Pos2::new(c.x + r * 0.9, c.y)],
                Stroke::new(1.6_f32, color),
            );
        }
        "viewer3d" => {
            let top = Pos2::new(c.x, c.y - r * 0.95);
            let tr = Pos2::new(c.x + r * 0.85, c.y - r * 0.45);
            let br = Pos2::new(c.x + r * 0.85, c.y + r * 0.45);
            let bot = Pos2::new(c.x, c.y + r * 0.95);
            let bl = Pos2::new(c.x - r * 0.85, c.y + r * 0.45);
            let tl = Pos2::new(c.x - r * 0.85, c.y - r * 0.45);
            for (a, b) in [(top, tr), (tr, br), (br, bot), (bot, bl), (bl, tl), (tl, top)] {
                painter.line_segment([a, b], s);
            }
            painter.line_segment([tl, c], s);
            painter.line_segment([tr, c], s);
            painter.line_segment([c, bot], s);
        }
        "slicer" => {
            for dy in [-0.55, 0.0, 0.55] {
                let y = c.y + r * dy;
                painter.line_segment(
                    [Pos2::new(c.x - r * 0.85, y), Pos2::new(c.x + r * 0.85, y)],
                    s,
                );
            }
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 0.9), Pos2::new(c.x, c.y + r * 0.9)],
                Stroke::new(1.2_f32, color),
            );
        }
        "data_manager" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.7, r * 1.4));
            painter.rect_stroke(b, 1.5, s, egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(b.left(), c.y - r * 0.15), Pos2::new(b.right(), c.y - r * 0.15)],
                s,
            );
        }
        "camera" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.8, r * 1.3));
            painter.rect_stroke(b, 2.0, s, egui::StrokeKind::Middle);
            painter.circle_stroke(c, r * 0.38, s);
        }
        "laser" => {
            painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)], s);
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 0.7), Pos2::new(c.x, c.y + r * 0.7)],
                s,
            );
            painter.circle_filled(c, 2.2, color);
        }
        "calibration" => {
            painter.circle_stroke(c, r * 0.85, s);
            painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)], s);
            painter.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)], s);
        }
        "reconstruction" => {
            for (dx, dy) in [
                (-0.6, -0.5),
                (0.0, -0.7),
                (0.6, -0.4),
                (-0.5, 0.2),
                (0.2, 0.1),
                (0.65, 0.5),
                (-0.1, 0.7),
            ] {
                painter.circle_filled(Pos2::new(c.x + r * dx, c.y + r * dy), 1.6, color);
            }
        }
        "mesh" => {
            let a = Pos2::new(c.x, c.y - r * 0.9);
            let b = Pos2::new(c.x + r * 0.9, c.y + r * 0.75);
            let d = Pos2::new(c.x - r * 0.9, c.y + r * 0.75);
            painter.line_segment([a, b], s);
            painter.line_segment([b, d], s);
            painter.line_segment([d, a], s);
            painter.line_segment([a, Pos2::new(c.x, c.y + r * 0.75)], s);
        }
        "hardware" => {
            let b = Rect::from_center_size(c, Vec2::splat(r * 1.4));
            painter.rect_stroke(b, 1.5, s, egui::StrokeKind::Middle);
            for offset in [-0.4, 0.4] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + r * offset, b.top() - 2.5),
                        Pos2::new(c.x + r * offset, b.top()),
                    ],
                    s,
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x + r * offset, b.bottom()),
                        Pos2::new(c.x + r * offset, b.bottom() + 2.5),
                    ],
                    s,
                );
            }
        }
        "serial" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.8, r * 1.4));
            painter.rect_stroke(b, 1.5, s, egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(c.x - r * 0.5, c.y - r * 0.25), Pos2::new(c.x - r * 0.15, c.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - r * 0.15, c.y), Pos2::new(c.x - r * 0.5, c.y + r * 0.25)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + r * 0.05, c.y + r * 0.25), Pos2::new(c.x + r * 0.55, c.y + r * 0.25)],
                s,
            );
        }
        "motor" => {
            painter.circle_stroke(c, r * 0.85, s);
            painter.circle_stroke(c, r * 0.3, s);
            painter.line_segment([c, Pos2::new(c.x + r * 0.65, c.y - r * 0.45)], s);
        }
        "device_config" | "settings" => {
            painter.circle_stroke(c, r * 0.45, s);
            for i in 0..6 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_3;
                let p1 = Pos2::new(c.x + angle.cos() * r * 0.58, c.y + angle.sin() * r * 0.58);
                let p2 = Pos2::new(c.x + angle.cos() * r * 0.92, c.y + angle.sin() * r * 0.92);
                painter.line_segment([p1, p2], s);
            }
        }
        "logs" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.5, r * 1.8));
            painter.rect_stroke(b, 1.5, s, egui::StrokeKind::Middle);
            for dy in [-0.4, 0.0, 0.4] {
                let y = c.y + r * dy;
                painter.line_segment(
                    [Pos2::new(c.x - r * 0.45, y), Pos2::new(c.x + r * 0.45, y)],
                    s,
                );
            }
        }
        "measurement" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.9, r * 0.9));
            painter.rect_stroke(b, 1.0, s, egui::StrokeKind::Middle);
            for dx in [-0.5, 0.0, 0.5] {
                let x = c.x + r * dx;
                painter.line_segment([Pos2::new(x, b.top()), Pos2::new(x, b.top() + r * 0.35)], s);
            }
        }
        "editor" => {
            painter.line_segment(
                [Pos2::new(c.x - r * 0.7, c.y + r * 0.7), Pos2::new(c.x + r * 0.7, c.y - r * 0.7)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - r * 0.7, c.y + r * 0.7), Pos2::new(c.x - r * 0.35, c.y + r * 0.7)],
                s,
            );
        }
        "batch" => {
            let b1 = Rect::from_center_size(Pos2::new(c.x - 1.5, c.y - 1.5), Vec2::splat(r * 1.3));
            let b2 = Rect::from_center_size(Pos2::new(c.x + 2.5, c.y + 2.5), Vec2::splat(r * 1.3));
            painter.rect_stroke(b1, 1.0, s, egui::StrokeKind::Middle);
            painter.rect_stroke(b2, 1.0, s, egui::StrokeKind::Middle);
        }
        "plugins" => {
            let b = Rect::from_center_size(c, Vec2::splat(r * 1.45));
            painter.rect_stroke(b, 1.5, s, egui::StrokeKind::Middle);
            painter.circle_filled(c, 2.0, color);
        }
        _ => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(r * 1.4)),
                2.0,
                s,
                egui::StrokeKind::Middle,
            );
        }
    }
}
