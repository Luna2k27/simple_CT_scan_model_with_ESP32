use std::path::Path;

use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

use crate::core::app_state::{ConfirmAction, ConfirmDialogState, PythonEngineStatus};
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::subsystems::ply_loader::LoadedModel3D;
use crate::subsystems::reconstruction::{
    MeshMethod, ReconstructionPipeline, ReconstructionRunState,
};
use crate::subsystems::rendering::{ModelLayer, OrbitCamera, ShadingMode};
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::error_state::error_state;
use crate::ui::components::loading_state::loading_state;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::theme::ThemePalette;

#[derive(Default)]
pub struct Viewer3DModule;

impl AppModule for Viewer3DModule {
    fn id(&self) -> &str {
        module_ids::VIEWER_3D
    }

    fn title(&self) -> &str {
        "3D Viewer"
    }

    fn icon(&self) -> &str {
        "viewer3d"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::Primary
    }

    fn description(&self) -> &str {
        "Interactive 3D point cloud and reconstructed mesh viewport with orbit, pan, and zoom controls."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_activate(&mut self, ctx: &mut ModuleContext<'_>) {
        ctx.subsystems
            .reconstruction
            .refresh_saved_scans(Path::new(&ctx.state.config.paths.scans_dir));

        // Auto-load the latest reconstructed scan if no model is currently displayed.
        if ctx.subsystems.rendering.loaded_model.is_none() {
            if let Some(ready) = ctx
                .subsystems
                .reconstruction
                .saved_scans
                .iter()
                .find(|s| s.mesh_path.is_some() || s.point_cloud_path.is_some())
                .map(|s| s.scan_id.clone())
            {
                ctx.subsystems.reconstruction.selected_scan_id = Some(ready.clone());
                ctx.events
                    .publish(AppEvent::LoadScanModelRequested { scan_id: ready });
            }
        }
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut ModuleContext<'_>) {
        if let AppEvent::ConfirmActionExecuted(ConfirmAction::ClearCurrentModel) = event {
            ctx.subsystems.rendering.clear_model();
            ctx.state.current_project.loaded_model = None;
            ctx.state
                .push_log("INFO", "3DViewer", "Cleared active model from viewport memory");
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        let engine_ready = matches!(ctx.state.python_status, PythonEngineStatus::Ready { .. });
        let is_reconstructing = ctx.subsystems.reconstruction.is_running();

        let badge = if is_reconstructing {
            ("Reconstructing...", BadgeTone::Accent)
        } else if ctx.subsystems.rendering.loaded_model.is_some() {
            ("Model Loaded", BadgeTone::Success)
        } else {
            ("Empty Viewport", BadgeTone::Neutral)
        };

        panel_header(ui, self.title(), self.description(), Some(badge));

        // Top scan dataset + reconstruction bar
        egui::Frame::new()
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Scan Dataset:").strong());
                    let scans = ctx.subsystems.reconstruction.saved_scans.clone();
                    let selected_label = ctx
                        .subsystems
                        .reconstruction
                        .selected_scan()
                        .map(|s| {
                            let tag = if s.mesh_path.is_some() {
                                "3D mesh ready"
                            } else if s.point_cloud_path.is_some() {
                                "point cloud ready"
                            } else {
                                "not reconstructed"
                            };
                            format!("{} ({} imgs — {})", s.scan_id, s.image_count, tag)
                        })
                        .unwrap_or_else(|| "No scans found".to_string());

                    egui::ComboBox::from_id_salt("viewer_scan_selector")
                        .selected_text(selected_label)
                        .width(280.0)
                        .show_ui(ui, |ui| {
                            if scans.is_empty() {
                                ui.label(
                                    RichText::new("Capture a dataset in Scanner first")
                                        .color(p.text_secondary),
                                );
                            } else {
                                for scan in &scans {
                                    let lbl = format!("{} ({} imgs)", scan.scan_id, scan.image_count);
                                    ui.selectable_value(
                                        &mut ctx.subsystems.reconstruction.selected_scan_id,
                                        Some(scan.scan_id.clone()),
                                        lbl,
                                    );
                                }
                            }
                        });

                    if ui.button("Refresh").clicked() {
                        ctx.subsystems
                            .reconstruction
                            .refresh_saved_scans(Path::new(&ctx.state.config.paths.scans_dir));
                    }

                    let selected_scan = ctx.subsystems.reconstruction.selected_scan().cloned();
                    let has_geometry = selected_scan
                        .as_ref()
                        .is_some_and(|s| s.mesh_path.is_some() || s.point_cloud_path.is_some());

                    if ui
                        .add_enabled(has_geometry && !is_reconstructing, egui::Button::new("Load 3D Model"))
                        .clicked()
                    {
                        if let Some(scan) = &selected_scan {
                            ctx.events.publish(AppEvent::LoadScanModelRequested {
                                scan_id: scan.scan_id.clone(),
                            });
                        }
                    }

                    let can_reconstruct = engine_ready
                        && !is_reconstructing
                        && selected_scan.as_ref().is_some_and(|s| s.image_count >= 3);

                    let recon_btn = egui::Button::new(
                        RichText::new("Reconstruct 3D").strong().color(if can_reconstruct {
                            Color32::WHITE
                        } else {
                            p.text_secondary
                        }),
                    )
                    .fill(if can_reconstruct {
                        p.accent
                    } else {
                        p.bg_secondary
                    });

                    if ui
                        .add_enabled(can_reconstruct, recon_btn)
                        .on_disabled_hover_text(
                            "Select a scan dataset with at least 3 images and ensure Python engine is ready.",
                        )
                        .clicked()
                    {
                        if let Some(scan) = &selected_scan {
                            ctx.events.publish(AppEvent::StartReconstructionRequested {
                                scan_dir: scan.scan_dir.display().to_string(),
                            });
                        }
                    }

                    if is_reconstructing && ui.button("Cancel").clicked() {
                        ctx.events.publish(AppEvent::CancelReconstructionRequested);
                    }
                });
            });

        // Live reconstruction progress / error feedback
        match ctx.subsystems.reconstruction.state.clone() {
            ReconstructionRunState::Running {
                scan_id,
                stage_index,
                stage_name,
                message,
                progress,
                ..
            } => {
                ui.add_space(8.0);
                loading_state(
                    ui,
                    &format!("[{scan_id}] Stage {stage_index}/7: {stage_name} — {message}"),
                    progress,
                );
            }
            ReconstructionRunState::Failed(err) => {
                ui.add_space(8.0);
                error_state(ui, "Reconstruction Failed", &err);
            }
            _ => {}
        }

        if let Some(err) = &ctx.subsystems.rendering.last_error {
            ui.add_space(8.0);
            error_state(ui, "3D Viewer Error", err);
        }

        ui.add_space(10.0);

        let has_model = ctx.subsystems.rendering.loaded_model.is_some();

        // Viewport container
        egui::Frame::new()
            .fill(p.bg_main)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(0))
            .show(ui, |ui| {
                // Viewport toolbar
                egui::Frame::new()
                    .fill(p.bg_sidebar)
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for layer in [ModelLayer::PointCloud, ModelLayer::Mesh] {
                                ui.selectable_value(
                                    &mut ctx.subsystems.rendering.active_layer,
                                    layer,
                                    layer.label(),
                                );
                            }
                            ui.separator();
                            for mode in [ShadingMode::Solid, ShadingMode::Wireframe, ShadingMode::Points] {
                                ui.selectable_value(
                                    &mut ctx.subsystems.rendering.shading_mode,
                                    mode,
                                    mode.label(),
                                );
                            }
                            ui.separator();

                            if ui
                                .add_enabled(has_model, egui::Button::new("Reset / Fit"))
                                .clicked()
                            {
                                if let Some(model) = ctx.subsystems.rendering.loaded_model.clone() {
                                    ctx.subsystems.rendering.camera.fit_model(&model);
                                }
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(has_model, egui::Button::new("Clear Model"))
                                    .clicked()
                                {
                                    ctx.state.confirm_dialog = Some(ConfirmDialogState {
                                        title: "Clear Current 3D Model?".to_string(),
                                        message: "Remove the loaded model from viewport memory? Original scan images and saved files remain preserved on disk.".to_string(),
                                        confirm_label: "Clear Model".to_string(),
                                        action: ConfirmAction::ClearCurrentModel,
                                    });
                                }
                                ui.label(
                                    RichText::new("Left-drag: Orbit | Right-drag: Pan | Scroll: Zoom")
                                        .small()
                                        .color(p.text_secondary),
                                );
                            });
                        });
                    });

                ui.separator();

                let avail_w = ui.available_width().max(320.0);
                let avail_h = ui.available_height().max(420.0);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(avail_w, avail_h), Sense::click_and_drag());

                // Orbit / Pan / Zoom interactions
                if resp.dragged_by(egui::PointerButton::Primary) {
                    let delta = resp.drag_delta();
                    if ui.input(|i| i.modifiers.shift) {
                        pan_camera(&mut ctx.subsystems.rendering.camera, delta);
                    } else {
                        ctx.subsystems.rendering.camera.yaw -= delta.x * 0.008;
                        ctx.subsystems.rendering.camera.pitch = (ctx.subsystems.rendering.camera.pitch
                            + delta.y * 0.008)
                            .clamp(-1.45, 1.45);
                    }
                }
                if resp.dragged_by(egui::PointerButton::Secondary)
                    || resp.dragged_by(egui::PointerButton::Middle)
                {
                    pan_camera(&mut ctx.subsystems.rendering.camera, resp.drag_delta());
                }
                if resp.hovered() {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll.abs() > 0.1 {
                        let factor = (1.0 - scroll * 0.0018).clamp(0.7, 1.3);
                        ctx.subsystems.rendering.camera.distance =
                            (ctx.subsystems.rendering.camera.distance * factor).clamp(0.05, 500.0);
                    }
                }

                let painter = ui.painter_at(rect);
                let bg = if p.is_dark {
                    Color32::from_rgb(0x0B, 0x11, 0x20)
                } else {
                    Color32::from_rgb(0xF8, 0xFA, 0xFC)
                };
                painter.rect_filled(rect, 0.0, bg);

                if let Some(model) = &ctx.subsystems.rendering.loaded_model {
                    if ctx.subsystems.rendering.show_grid {
                        draw_ground_grid(&painter, rect, &ctx.subsystems.rendering.camera, model, p);
                    }
                    draw_model_3d(
                        &painter,
                        rect,
                        &ctx.subsystems.rendering.camera,
                        model,
                        ctx.subsystems.rendering.active_layer,
                        ctx.subsystems.rendering.shading_mode,
                        ctx.subsystems.rendering.point_size,
                        p.is_dark,
                    );
                    draw_axis_gizmo(&painter, rect, &ctx.subsystems.rendering.camera);
                } else {
                    let center_rect = Rect::from_center_size(
                        rect.center(),
                        Vec2::new(360.0_f32.min(rect.width() - 24.0), 140.0),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(center_rect));
                    child.centered_and_justified(|ui| {
                        empty_state(
                            ui,
                            "viewer3d",
                            "No 3D Model Loaded",
                            "Select a scan dataset above and click 'Reconstruct 3D' or 'Load 3D Model'.",
                        );
                    });
                }
            });
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);

        ui.label(RichText::new("Viewport Display").strong());
        ui.add_space(6.0);
        ui.checkbox(&mut ctx.subsystems.rendering.show_grid, "Show Reference Grid");
        ui.horizontal(|ui| {
            ui.label("Point Size:");
            ui.add(egui::Slider::new(&mut ctx.subsystems.rendering.point_size, 1.0..=6.0));
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Reconstruction Options").strong());
        ui.add_space(6.0);
        egui::ComboBox::from_label("Pipeline")
            .selected_text(ctx.subsystems.reconstruction.pipeline.label())
            .show_ui(ui, |ui| {
                for pipe in [
                    ReconstructionPipeline::StandardColmap,
                    ReconstructionPipeline::MulticolorPolyhedron,
                ] {
                    ui.selectable_value(
                        &mut ctx.subsystems.reconstruction.pipeline,
                        pipe,
                        pipe.label(),
                    );
                }
            });
        ui.add_space(4.0);
        egui::ComboBox::from_label("Mesh Method")
            .selected_text(ctx.subsystems.reconstruction.mesh_method.label())
            .show_ui(ui, |ui| {
                for method in [MeshMethod::Poisson, MeshMethod::BallPivoting] {
                    ui.selectable_value(
                        &mut ctx.subsystems.reconstruction.mesh_method,
                        method,
                        method.label(),
                    );
                }
            });
        ui.checkbox(
            &mut ctx.subsystems.reconstruction.use_target_masks,
            "Use Target ROI Masks",
        )
        .on_hover_text("Focus COLMAP feature extraction inside locked target bounding boxes to ignore static background.");

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Model Information").strong());
        ui.add_space(4.0);

        if let Some(model) = &ctx.subsystems.rendering.loaded_model {
            ui.label(
                RichText::new(format!("Model: {}", model.name))
                    .small()
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(
                RichText::new(format!("Point Cloud: {} pts", model.points.len()))
                    .small()
                    .color(p.text_secondary),
            );
            ui.label(
                RichText::new(format!(
                    "Mesh: {} verts / {} tris",
                    model.mesh_vertices.len(),
                    model.mesh_triangles.len()
                ))
                .small()
                .color(p.text_secondary),
            );
            let ext_x = model.bounds_max[0] - model.bounds_min[0];
            let ext_y = model.bounds_max[1] - model.bounds_min[1];
            let ext_z = model.bounds_max[2] - model.bounds_min[2];
            ui.label(
                RichText::new(format!("Bounds: {:.2} x {:.2} x {:.2}", ext_x, ext_y, ext_z))
                    .small()
                    .color(p.text_secondary),
            );
        } else {
            ui.label(
                RichText::new("No model loaded.")
                    .small()
                    .color(p.text_secondary),
            );
        }

        if let Some(report) = &ctx.subsystems.reconstruction.last_report {
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Last Reconstruction Report").strong());
            ui.label(
                RichText::new(format!(
                    "Registered Views: {}/{}",
                    report.registered_images, report.total_images
                ))
                .small()
                .color(p.text_primary),
            );
            ui.label(
                RichText::new(format!("Duration: {:.2}s ({})", report.elapsed_seconds, report.mesh_method))
                    .small()
                    .color(p.text_secondary),
            );
            for warn in &report.warnings {
                ui.add_space(2.0);
                ui.label(RichText::new(format!("! {warn}")).small().color(p.warning));
            }
        }
    }
}

fn pan_camera(cam: &mut OrbitCamera, delta: Vec2) {
    let (right, up, _) = cam.basis();
    let speed = cam.distance * 0.0022;
    for i in 0..3 {
        cam.target[i] -= right[i] * delta.x * speed;
        cam.target[i] += up[i] * delta.y * speed;
    }
}

fn draw_ground_grid(
    painter: &egui::Painter,
    rect: Rect,
    cam: &OrbitCamera,
    model: &LoadedModel3D,
    p: ThemePalette,
) {
    let y = model.bounds_min[1];
    let half = (model.radius * 1.6).max(0.5);
    let steps = 8;
    let stroke = Stroke::new(1.0_f32, p.border);
    let cx = model.center[0];
    let cz = model.center[2];

    for i in -steps..=steps {
        let t = (i as f32 / steps as f32) * half;
        if let (Some((a, _)), Some((b, _))) = (
            cam.project([cx - half, y, cz + t], rect),
            cam.project([cx + half, y, cz + t], rect),
        ) {
            painter.line_segment([a, b], stroke);
        }
        if let (Some((a, _)), Some((b, _))) = (
            cam.project([cx + t, y, cz - half], rect),
            cam.project([cx + t, y, cz + half], rect),
        ) {
            painter.line_segment([a, b], stroke);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_model_3d(
    painter: &egui::Painter,
    rect: Rect,
    cam: &OrbitCamera,
    model: &LoadedModel3D,
    layer: ModelLayer,
    shading: ShadingMode,
    point_size: f32,
    is_dark: bool,
) {
    let use_mesh = layer != ModelLayer::PointCloud && !model.mesh_triangles.is_empty();

    if !use_mesh || shading == ShadingMode::Points {
        let verts = if use_mesh {
            &model.mesh_vertices
        } else {
            &model.points
        };
        let mut projected: Vec<(Pos2, f32, Color32)> = Vec::with_capacity(verts.len());
        for pt in verts {
            if let Some((pos, depth)) = cam.project(pt.pos, rect) {
                if rect.contains(pos) {
                    projected.push((
                        pos,
                        depth,
                        Color32::from_rgb(pt.color[0], pt.color[1], pt.color[2]),
                    ));
                }
            }
        }
        projected.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (pos, _, color) in projected {
            painter.circle_filled(pos, point_size, color);
        }
        return;
    }

    // Project mesh vertices once.
    let projected_verts: Vec<Option<(Pos2, f32)>> = model
        .mesh_vertices
        .iter()
        .map(|v| cam.project(v.pos, rect))
        .collect();

    let (_, _, fwd) = cam.basis();
    let light_dir = [-fwd[0], -fwd[1], -fwd[2]];

    struct RenderTri {
        pts: [Pos2; 3],
        depth: f32,
        fill: Color32,
    }

    let mut tris: Vec<RenderTri> = Vec::with_capacity(model.mesh_triangles.len());
    for &[i0, i1, i2] in &model.mesh_triangles {
        let (Some(v0), Some(v1), Some(v2)) = (
            model.mesh_vertices.get(i0 as usize),
            model.mesh_vertices.get(i1 as usize),
            model.mesh_vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let (Some((p0, d0)), Some((p1, d1)), Some((p2, d2))) = (
            projected_verts[i0 as usize],
            projected_verts[i1 as usize],
            projected_verts[i2 as usize],
        ) else {
            continue;
        };

        let e1 = [
            v1.pos[0] - v0.pos[0],
            v1.pos[1] - v0.pos[1],
            v1.pos[2] - v0.pos[2],
        ];
        let e2 = [
            v2.pos[0] - v0.pos[0],
            v2.pos[1] - v0.pos[1],
            v2.pos[2] - v0.pos[2],
        ];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
        let ndotl = ((nx * light_dir[0] + ny * light_dir[1] + nz * light_dir[2]) / nlen).abs();
        let shade = 0.35 + 0.65 * ndotl;

        let r = ((v0.color[0] as f32 + v1.color[0] as f32 + v2.color[0] as f32) / 3.0 * shade)
            .clamp(0.0, 255.0) as u8;
        let g = ((v0.color[1] as f32 + v1.color[1] as f32 + v2.color[1] as f32) / 3.0 * shade)
            .clamp(0.0, 255.0) as u8;
        let b = ((v0.color[2] as f32 + v1.color[2] as f32 + v2.color[2] as f32) / 3.0 * shade)
            .clamp(0.0, 255.0) as u8;

        tris.push(RenderTri {
            pts: [p0, p1, p2],
            depth: (d0 + d1 + d2) / 3.0,
            fill: Color32::from_rgb(r, g, b),
        });
    }

    tris.sort_by(|a, b| b.depth.total_cmp(&a.depth));

    let wire_color = if is_dark {
        Color32::from_rgb(0x60, 0xA5, 0xFA)
    } else {
        Color32::from_rgb(0x1D, 0x4E, 0xD8)
    };

    for tri in tris {
        match shading {
            ShadingMode::Solid => {
                painter.add(Shape::convex_polygon(
                    tri.pts.to_vec(),
                    tri.fill,
                    Stroke::NONE,
                ));
            }
            ShadingMode::Wireframe => {
                let s = Stroke::new(1.0_f32, wire_color);
                painter.line_segment([tri.pts[0], tri.pts[1]], s);
                painter.line_segment([tri.pts[1], tri.pts[2]], s);
                painter.line_segment([tri.pts[2], tri.pts[0]], s);
            }
            ShadingMode::Points => {}
        }
    }
}

fn draw_axis_gizmo(painter: &egui::Painter, rect: Rect, cam: &OrbitCamera) {
    let origin = Pos2::new(rect.left() + 42.0, rect.bottom() - 42.0);
    let (right, up, _) = cam.basis();
    let len = 24.0;

    let axes = [
        ([1.0, 0.0, 0.0], Color32::from_rgb(0xEF, 0x44, 0x44), "X"),
        ([0.0, 1.0, 0.0], Color32::from_rgb(0x22, 0xC5, 0x5E), "Y"),
        ([0.0, 0.0, 1.0], Color32::from_rgb(0x3B, 0x82, 0xF6), "Z"),
    ];

    for (axis, color, label) in axes {
        let sx = axis[0] * right[0] + axis[1] * right[1] + axis[2] * right[2];
        let sy = axis[0] * up[0] + axis[1] * up[1] + axis[2] * up[2];
        let tip = Pos2::new(origin.x + sx * len, origin.y - sy * len);
        painter.line_segment([origin, tip], Stroke::new(2.0_f32, color));
        painter.text(
            tip,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.5),
            color,
        );
    }
}
