use egui::{Color32, Pos2, Rect, Stroke, Vec2};

/// Draws crisp stroke-based icons independent of OS emoji fonts.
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
            for (a, b) in [
                (top, tr),
                (tr, br),
                (br, bot),
                (bot, bl),
                (bl, tl),
                (tl, top),
                (tl, c),
                (tr, c),
                (c, bot),
            ] {
                painter.line_segment([a, b], s);
            }
            painter.circle_filled(c, 2.2, color);
        }
        "menu" => {
            for offset in [-0.55, 0.0, 0.55] {
                let y = c.y + r * offset;
                painter.line_segment(
                    [Pos2::new(c.x - r * 0.8, y), Pos2::new(c.x + r * 0.8, y)],
                    s,
                );
            }
        }
        "inspector" => {
            let box_rect = Rect::from_center_size(c, Vec2::new(r * 1.8, r * 1.5));
            painter.rect_stroke(box_rect, 2.0, s, egui::StrokeKind::Middle);
            let split_x = box_rect.right() - r * 0.55;
            painter.line_segment(
                [
                    Pos2::new(split_x, box_rect.top()),
                    Pos2::new(split_x, box_rect.bottom()),
                ],
                s,
            );
        }
        "workspace" => {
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
        "camera" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.8, r * 1.3));
            painter.rect_stroke(b, 2.0, s, egui::StrokeKind::Middle);
            painter.circle_stroke(c, r * 0.38, s);
        }
        "scanner" => {
            painter.circle_stroke(c, r * 0.85, s);
            painter.circle_filled(c, 2.2, color);
            for angle in [0.0_f32, 1.57, 3.14, 4.71] {
                let p1 = Pos2::new(c.x + angle.cos() * r * 0.5, c.y + angle.sin() * r * 0.5);
                let p2 = Pos2::new(c.x + angle.cos() * r * 1.05, c.y + angle.sin() * r * 1.05);
                painter.line_segment([p1, p2], s);
            }
        }
        "viewer3d" => {
            let top = Pos2::new(c.x, c.y - r * 0.95);
            let tr = Pos2::new(c.x + r * 0.85, c.y - r * 0.45);
            let br = Pos2::new(c.x + r * 0.85, c.y + r * 0.45);
            let bot = Pos2::new(c.x, c.y + r * 0.95);
            let bl = Pos2::new(c.x - r * 0.85, c.y + r * 0.45);
            let tl = Pos2::new(c.x - r * 0.85, c.y - r * 0.45);
            for (a, b) in [
                (top, tr),
                (tr, br),
                (br, bot),
                (bot, bl),
                (bl, tl),
                (tl, top),
                (tl, c),
                (tr, c),
                (c, bot),
            ] {
                painter.line_segment([a, b], s);
            }
        }
        "project" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.8, r * 1.4));
            painter.rect_stroke(b, 1.5, s, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(b.left(), c.y - r * 0.2),
                    Pos2::new(b.right(), c.y - r * 0.2),
                ],
                s,
            );
        }
        "export" => {
            let b = Rect::from_center_size(c, Vec2::new(r * 1.6, r * 1.3));
            painter.line_segment([b.left_bottom(), b.right_bottom()], s);
            painter.line_segment([b.left_bottom(), Pos2::new(b.left(), c.y + r * 0.1)], s);
            painter.line_segment([b.right_bottom(), Pos2::new(b.right(), c.y + r * 0.1)], s);
            painter.line_segment(
                [Pos2::new(c.x, c.y + r * 0.3), Pos2::new(c.x, c.y - r * 0.85)],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.4, c.y - r * 0.45),
                    Pos2::new(c.x, c.y - r * 0.85),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.4, c.y - r * 0.45),
                    Pos2::new(c.x, c.y - r * 0.85),
                ],
                s,
            );
        }
        "settings" => {
            painter.circle_stroke(c, r * 0.45, s);
            for i in 0..6 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_3;
                let p1 = Pos2::new(c.x + angle.cos() * r * 0.58, c.y + angle.sin() * r * 0.58);
                let p2 = Pos2::new(c.x + angle.cos() * r * 0.92, c.y + angle.sin() * r * 0.92);
                painter.line_segment([p1, p2], s);
            }
        }
        "about" => {
            painter.circle_stroke(c, r * 0.88, s);
            painter.circle_filled(Pos2::new(c.x, c.y - r * 0.35), 1.3, color);
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 0.08), Pos2::new(c.x, c.y + r * 0.48)],
                s,
            );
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
