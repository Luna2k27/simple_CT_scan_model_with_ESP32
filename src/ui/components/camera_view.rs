use std::time::{Duration, Instant};

use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::core::events::AppEvent;
use crate::core::module_interface::ModuleContext;
use crate::subsystems::camera::{PolyhedronLiveState, TargetLockState};
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

const LOCK_GREEN: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
const LOCK_LOST_AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);

/// Draws the live camera texture with an outline-only (transparent interior) green target lock
/// rectangle and optional outline-only multicolored polyhedron face overlays.
pub fn render_interactive_camera_image(
    ui: &mut egui::Ui,
    tex: &egui::TextureHandle,
    draw_size: Vec2,
    target_lock: &TargetLockState,
    polyhedron: &PolyhedronLiveState,
    drag_start: &mut Option<Pos2>,
    events: &mut crate::core::events::EventBus,
) {
    let (img_rect, resp) = ui.allocate_exact_size(draw_size, Sense::click_and_drag());
    let painter = ui.painter_at(img_rect);

    painter.image(
        tex.id(),
        img_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    // Optional live polyhedron face outlines (outline-only, completely transparent interior).
    if polyhedron.enabled && polyhedron.detected {
        for face in &polyhedron.faces {
            if face.polygon.len() < 3 {
                continue;
            }
            let pts: Vec<Pos2> = face
                .polygon
                .iter()
                .map(|[nx, ny]| {
                    Pos2::new(
                        img_rect.left() + nx * img_rect.width(),
                        img_rect.top() + ny * img_rect.height(),
                    )
                })
                .collect();
            let face_color = Color32::from_rgb(face.rgb[0], face.rgb[1], face.rgb[2]);
            let stroke = Stroke::new(2.0_f32, face_color);
            for i in 0..pts.len() {
                let a = pts[i];
                let b = pts[(i + 1) % pts.len()];
                painter.line_segment([a, b], stroke);
            }

            let cpos = Pos2::new(
                img_rect.left() + face.centroid[0] * img_rect.width(),
                img_rect.top() + face.centroid[1] * img_rect.height(),
            );
            let label = format!("F{}: {}", face.face_index + 1, face.color_name);
            let galley =
                painter.layout_no_wrap(label, egui::FontId::proportional(11.0), Color32::WHITE);
            let badge_rect = Rect::from_center_size(
                cpos,
                Vec2::new(galley.size().x + 8.0, galley.size().y + 4.0),
            );
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(3),
                Color32::from_black_alpha(170),
            );
            painter.rect_stroke(
                badge_rect,
                CornerRadius::same(3),
                Stroke::new(1.0_f32, face_color),
                egui::StrokeKind::Middle,
            );
            painter.galley(
                Pos2::new(badge_rect.left() + 4.0, badge_rect.top() + 2.0),
                galley,
                Color32::WHITE,
            );
        }
    }

    // Draw locked target outline ONLY — no interior fill or shading.
    if target_lock.locked {
        if let Some([nx, ny, nw, nh]) = target_lock.bbox {
            let box_rect = Rect::from_min_size(
                Pos2::new(
                    img_rect.left() + nx * img_rect.width(),
                    img_rect.top() + ny * img_rect.height(),
                ),
                Vec2::new(nw * img_rect.width(), nh * img_rect.height()),
            )
            .intersect(img_rect);

            let is_lost = target_lock.status == "lost";
            let stroke_color = if is_lost { LOCK_LOST_AMBER } else { LOCK_GREEN };

            painter.rect_stroke(
                box_rect,
                CornerRadius::same(2),
                Stroke::new(2.2_f32, stroke_color),
                egui::StrokeKind::Middle,
            );

            // Crisp corner brackets
            let corner_len = 12.0_f32
                .min(box_rect.width() * 0.25)
                .min(box_rect.height() * 0.25);
            let corner_stroke = Stroke::new(3.2_f32, stroke_color);
            let tl = box_rect.left_top();
            let tr = box_rect.right_top();
            let bl = box_rect.left_bottom();
            let br = box_rect.right_bottom();
            for (a, b) in [
                (tl, Pos2::new(tl.x + corner_len, tl.y)),
                (tl, Pos2::new(tl.x, tl.y + corner_len)),
                (tr, Pos2::new(tr.x - corner_len, tr.y)),
                (tr, Pos2::new(tr.x, tr.y + corner_len)),
                (bl, Pos2::new(bl.x + corner_len, bl.y)),
                (bl, Pos2::new(bl.x, bl.y - corner_len)),
                (br, Pos2::new(br.x - corner_len, br.y)),
                (br, Pos2::new(br.x, br.y - corner_len)),
            ] {
                painter.line_segment([a, b], corner_stroke);
            }

            // Status label pill anchored outside the top-left of the locked outline
            let tag_text = if is_lost {
                "TARGET LOST — Click object".to_string()
            } else {
                format!(
                    "LOCKED {:.0}%",
                    (target_lock.confidence * 100.0).clamp(0.0, 100.0)
                )
            };
            let tag_pos = Pos2::new(
                box_rect.left(),
                (box_rect.top() - 20.0).max(img_rect.top() + 2.0),
            );
            let galley = painter.layout_no_wrap(
                tag_text,
                egui::FontId::proportional(11.5),
                Color32::WHITE,
            );
            let tag_rect = Rect::from_min_size(
                tag_pos,
                Vec2::new(galley.size().x + 10.0, galley.size().y + 4.0),
            );
            painter.rect_filled(tag_rect, CornerRadius::same(3), stroke_color);
            painter.galley(
                Pos2::new(tag_rect.left() + 5.0, tag_rect.top() + 2.0),
                galley,
                Color32::WHITE,
            );
        }
    }

    // Handle click or drag-to-select target when Target Lock mode is enabled (outline-only preview).
    if target_lock.enabled {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                *drag_start = Some(pos);
            }
        }

        if let Some(start) = *drag_start {
            if let Some(curr) = ui.ctx().pointer_interact_pos() {
                let drag_rect = Rect::from_two_pos(start, curr).intersect(img_rect);
                if drag_rect.width() > 10.0 && drag_rect.height() > 10.0 {
                    painter.rect_stroke(
                        drag_rect,
                        CornerRadius::same(2),
                        Stroke::new(2.0_f32, LOCK_GREEN),
                        egui::StrokeKind::Middle,
                    );
                }

                if resp.drag_stopped() {
                    if drag_rect.width() > 14.0 && drag_rect.height() > 14.0 {
                        let nx = ((drag_rect.left() - img_rect.left()) / img_rect.width())
                            .clamp(0.0, 1.0);
                        let ny = ((drag_rect.top() - img_rect.top()) / img_rect.height())
                            .clamp(0.0, 1.0);
                        let nw = (drag_rect.width() / img_rect.width()).clamp(0.05, 1.0);
                        let nh = (drag_rect.height() / img_rect.height()).clamp(0.05, 1.0);
                        events.publish(AppEvent::LockTargetBoxRequested {
                            x: nx,
                            y: ny,
                            w: nw,
                            h: nh,
                        });
                    }
                    *drag_start = None;
                }
            } else if resp.drag_stopped() {
                *drag_start = None;
            }
        }

        if resp.clicked() {
            *drag_start = None;
            if let Some(pos) = resp.interact_pointer_pos() {
                if img_rect.contains(pos) {
                    let nx = ((pos.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0);
                    let ny = ((pos.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0);
                    events.publish(AppEvent::LockTargetPointRequested { x: nx, y: ny });
                }
            }
        }
    } else {
        *drag_start = None;
    }
}

/// Full-window expanded / zoomed live camera preview overlay shared by Scanner and Camera Studio.
pub fn render_expanded_camera_modal(
    egui_ctx: &egui::Context,
    tex: Option<&egui::TextureHandle>,
    drag_start: &mut Option<Pos2>,
    ctx: &mut ModuleContext<'_>,
) {
    if !ctx.subsystems.camera.expanded_preview_open {
        return;
    }

    if egui_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ctx.subsystems.camera.expanded_preview_open = false;
        return;
    }

    let p = ThemePalette::for_mode(ctx.state.theme);
    let screen = egui_ctx.screen_rect();
    let modal_size = Vec2::new(
        (screen.width() * 0.94).max(640.0),
        (screen.height() * 0.90).max(460.0),
    );

    let mut open = ctx.subsystems.camera.expanded_preview_open;
    egui::Window::new("Expanded Live Camera View")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(modal_size)
        .frame(
            egui::Frame::new()
                .fill(p.bg_main)
                .stroke(Stroke::new(1.5_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12)),
        )
        .show(egui_ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Target Lock toggle
                let lock_on = ctx.subsystems.camera.target_lock.enabled;
                let lock_btn_lbl = if lock_on {
                    "Target Lock: ON"
                } else {
                    "Target Lock: OFF"
                };
                if ui.selectable_label(lock_on, lock_btn_lbl).clicked() {
                    ctx.subsystems.camera.target_lock.enabled = !lock_on;
                }

                if ctx.subsystems.camera.target_lock.locked && ui.button("Unlock Target").clicked()
                {
                    ctx.events.publish(AppEvent::ClearTargetRequested);
                } else if ctx.subsystems.camera.polyhedron.enabled
                    && ctx.subsystems.camera.polyhedron.detected
                {
                    if let Some([x, y, w, h]) = ctx.subsystems.camera.polyhedron.bbox {
                        if ui
                            .button("Auto-Lock")
                            .on_hover_text("Lock outline-only green box onto detected multicolored polyhedron")
                            .clicked()
                        {
                            ctx.events.publish(AppEvent::LockTargetBoxRequested { x, y, w, h });
                        }
                    }
                }

                // Polyhedron color-face recognition toggle
                let poly_on = ctx.subsystems.camera.polyhedron.enabled;
                let expected_faces = ctx.subsystems.camera.polyhedron.expected_lateral_faces;
                let poly_lbl = if poly_on {
                    format!(
                        "Polyhedron 360°: ON ({}/{})",
                        ctx.subsystems.camera.polyhedron.seen_face_count,
                        expected_faces
                    )
                } else {
                    "Polyhedron 360°: OFF".to_string()
                };
                if ui.selectable_label(poly_on, poly_lbl).clicked() {
                    ctx.events.publish(AppEvent::SetPolyhedronRecognitionRequested {
                        enabled: !poly_on,
                        expected_lateral_faces: Some(expected_faces),
                    });
                }

                if poly_on {
                    let tone = if ctx.subsystems.camera.polyhedron.cycle_completed {
                        BadgeTone::Success
                    } else {
                        BadgeTone::Accent
                    };
                    status_badge(
                        ui,
                        &format!("{:.0}° / 360°", ctx.subsystems.camera.polyhedron.estimated_angle_deg),
                        tone,
                    );
                }

                ui.separator();

                // Zoom controls
                ui.label(RichText::new("Zoom:").small().color(p.text_secondary));
                for (label, z) in [("Fit", 0.0_f32), ("100%", 1.0), ("150%", 1.5), ("200%", 2.0)] {
                    let active = (ctx.subsystems.camera.preview_zoom - z).abs() < 0.01;
                    if ui.selectable_label(active, label).clicked() {
                        ctx.subsystems.camera.preview_zoom = z;
                    }
                }

                // Quick scan controls if session is active
                if ctx.subsystems.scanning.is_active() {
                    ui.separator();
                    let can_cap = ctx.state.camera_status.is_connected()
                        && !ctx.subsystems.scanning.capture_in_flight;
                    if ui
                        .add_enabled(can_cap, egui::Button::new("Capture Frame (Space)"))
                        .clicked()
                    {
                        ctx.events.publish(AppEvent::CaptureFrameRequested);
                    }

                    let auto_on = ctx.subsystems.scanning.auto_capture_running;
                    let auto_lbl = if auto_on {
                        "Auto Capture: ON"
                    } else {
                        "Auto Capture: OFF"
                    };
                    if ui.selectable_label(auto_on, auto_lbl).clicked() {
                        ctx.subsystems.scanning.auto_capture_running = !auto_on;
                        if !auto_on {
                            ctx.subsystems.scanning.next_auto_capture_at = Some(
                                Instant::now()
                                    + Duration::from_secs_f32(
                                        ctx.subsystems.scanning.interval_seconds.max(0.5),
                                    ),
                            );
                        } else {
                            ctx.subsystems.scanning.next_auto_capture_at = None;
                        }
                    }

                    status_badge(
                        ui,
                        &format!(
                            "{}/{} frames",
                            ctx.subsystems.scanning.frames.len(),
                            ctx.subsystems.scanning.target_frames
                        ),
                        BadgeTone::Accent,
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close (Esc)").clicked() {
                        ctx.subsystems.camera.expanded_preview_open = false;
                    }
                    if let Some((w, h)) = ctx.subsystems.camera.actual_resolution {
                        ui.label(
                            RichText::new(format!(
                                "{w}x{h} | {:.1} FPS",
                                ctx.subsystems.camera.measured_fps
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                });
            });

            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Click an object to lock (outline-only green box), drag to draw a custom box, or click another object to switch target.",
                )
                .small()
                .color(p.text_secondary),
            );
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            if let Some(texture) = tex {
                let tex_size = texture.size_vec2();
                let avail = ui.available_size();
                let zoom = ctx.subsystems.camera.preview_zoom;

                if zoom <= 0.01 {
                    let scale = (avail.x / tex_size.x).min(avail.y / tex_size.y);
                    let draw_size = tex_size * scale.max(0.1);
                    ui.centered_and_justified(|ui| {
                        render_interactive_camera_image(
                            ui,
                            texture,
                            draw_size,
                            &ctx.subsystems.camera.target_lock,
                            &ctx.subsystems.camera.polyhedron,
                            drag_start,
                            ctx.events,
                        );
                    });
                } else {
                    let draw_size = tex_size * zoom;
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            render_interactive_camera_image(
                                ui,
                                texture,
                                draw_size,
                                &ctx.subsystems.camera.target_lock,
                                &ctx.subsystems.camera.polyhedron,
                                drag_start,
                                ctx.events,
                            );
                        });
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("No live camera stream active.").color(p.text_secondary),
                    );
                });
            }
        });

    if !open {
        ctx.subsystems.camera.expanded_preview_open = false;
    }
}
