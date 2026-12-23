use std::hash::{Hash, Hasher};
use std::path::Path;

use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

use crate::core::app_state::{ConfirmAction, ConfirmDialogState, PythonEngineStatus};
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::subsystems::ply_loader::{LoadedModel3D, Point3D};
use crate::subsystems::reconstruction::{
    MeshMethod, ReconstructionPipeline, ReconstructionRunState,
};
use crate::subsystems::rendering::{
    compute_multi_slice_stack, sample_volume_slice_rgba, ModelLayer, OrbitCamera, ShadingMode,
    SliceLayoutMode, SlicePlaneMode, SliceSettings, TomographicSlice, ViewMode,
};
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::error_state::error_state;
use crate::ui::components::loading_state::loading_state;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

const SLICE_TEX_RES: usize = 64;

#[derive(Default)]
pub struct Viewer3DModule {
    slice_textures: Vec<egui::TextureHandle>,
    slice_cache_key: u64,
}

impl Viewer3DModule {
    fn sync_slice_textures(
        &mut self,
        egui_ctx: &egui::Context,
        model: &LoadedModel3D,
        stack: &[TomographicSlice],
    ) {
        if model.volume.is_none() {
            self.slice_textures.clear();
            self.slice_cache_key = 0;
            return;
        }

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        model.name.hash(&mut hasher);
        stack.len().hash(&mut hasher);
        for s in stack {
            (s.axis.index()).hash(&mut hasher);
            s.plane_coord.to_bits().hash(&mut hasher);
        }
        let key = hasher.finish();
        if key == self.slice_cache_key && self.slice_textures.len() == stack.len() {
            return;
        }

        self.slice_cache_key = key;
        self.slice_textures.clear();
        for (idx, s) in stack.iter().enumerate() {
            if let Some(rgba) = sample_volume_slice_rgba(model, s, SLICE_TEX_RES) {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [SLICE_TEX_RES, SLICE_TEX_RES],
                    &rgba,
                );
                let handle = egui_ctx.load_texture(
                    format!("tomo_slice_2d_{idx}"),
                    img,
                    egui::TextureOptions::LINEAR,
                );
                self.slice_textures.push(handle);
            }
        }
    }
}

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
        "Opaque 3D surface, multi-slice tomographic cross-section simulation, and point cloud viewport."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_activate(&mut self, ctx: &mut ModuleContext<'_>) {
        ctx.subsystems
            .reconstruction
            .refresh_saved_scans(Path::new(&ctx.state.config.paths.scans_dir));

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
            ctx.subsystems.presets.active_preset_id = None;
            ctx.state.current_project.loaded_model = None;
            self.slice_textures.clear();
            self.slice_cache_key = 0;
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

        // Top scan dataset + preset model bar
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
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            if scans.is_empty() {
                                ui.label(
                                    RichText::new("Capture a dataset in Scanner first")
                                        .color(p.text_secondary),
                                );
                            } else {
                                for scan in &scans {
                                    let lbl =
                                        format!("{} ({} imgs)", scan.scan_id, scan.image_count);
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
                        .add_enabled(
                            has_geometry && !is_reconstructing,
                            egui::Button::new("Load Scan"),
                        )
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

                    ui.separator();
                    ui.label(RichText::new("Preset:").strong());
                    let preset_list = ctx.subsystems.presets.presets().to_vec();
                    let selected_preset_label = ctx
                        .subsystems
                        .presets
                        .selected_preset()
                        .map(|pr| pr.name.clone())
                        .unwrap_or_else(|| "Select preset...".to_string());

                    egui::ComboBox::from_id_salt("viewer_preset_selector")
                        .selected_text(selected_preset_label)
                        .width(225.0)
                        .show_ui(ui, |ui| {
                            for preset in &preset_list {
                                ui.selectable_value(
                                    &mut ctx.subsystems.presets.selected_preset_id,
                                    preset.id.clone(),
                                    format!("{} ({})", preset.name, preset.category),
                                );
                            }
                        });

                    let chosen_preset_id = ctx.subsystems.presets.selected_preset_id.clone();
                    if ui
                        .add_enabled(
                            !chosen_preset_id.is_empty() && !is_reconstructing,
                            egui::Button::new("Load Preset"),
                        )
                        .on_hover_text(
                            "Load opaque 3D surface and tomographic volume preset (Cube, Human Brain, CT Phantom).",
                        )
                        .clicked()
                    {
                        ctx.events.publish(AppEvent::LoadPresetModelRequested {
                            preset_id: chosen_preset_id,
                        });
                    }

                    if ctx.subsystems.presets.active_preset_id.is_some() {
                        status_badge(ui, "Preset Active", BadgeTone::Accent);
                    }
                });
            });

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
                            ui.label(
                                RichText::new("View:")
                                    .small()
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            let current_view = ctx.subsystems.rendering.view_mode;
                            for mode in ViewMode::ALL {
                                if ui
                                    .selectable_label(current_view == mode, mode.label())
                                    .clicked()
                                {
                                    ctx.subsystems.rendering.set_view_mode(mode);
                                }
                            }
                            ui.separator();

                            match ctx.subsystems.rendering.view_mode {
                                ViewMode::Mesh3D => {
                                    for mode in [ShadingMode::Solid, ShadingMode::Wireframe] {
                                        ui.selectable_value(
                                            &mut ctx.subsystems.rendering.shading_mode,
                                            mode,
                                            mode.label(),
                                        );
                                    }
                                }
                                ViewMode::Slice => {
                                    ui.label(
                                        RichText::new("Planes:")
                                            .small()
                                            .color(p.text_secondary),
                                    );
                                    for pm in SlicePlaneMode::ALL {
                                        if ui
                                            .selectable_label(
                                                ctx.subsystems.rendering.slice.plane_mode == pm,
                                                pm.short_label(),
                                            )
                                            .clicked()
                                        {
                                            ctx.subsystems.rendering.slice.plane_mode = pm;
                                            let max_idx = ctx
                                                .subsystems
                                                .rendering
                                                .slice
                                                .resolved_planes()
                                                .len()
                                                .saturating_sub(1);
                                            ctx.subsystems.rendering.slice.active_slice_index =
                                                ctx.subsystems
                                                    .rendering
                                                    .slice
                                                    .active_slice_index
                                                    .min(max_idx);
                                        }
                                    }
                                    ui.separator();

                                    if matches!(
                                        ctx.subsystems.rendering.slice.plane_mode,
                                        SlicePlaneMode::Parallel(_)
                                    ) {
                                        ui.label(
                                            RichText::new("Slices:")
                                                .small()
                                                .color(p.text_secondary),
                                        );
                                        if ui
                                            .add(
                                                egui::DragValue::new(
                                                    &mut ctx.subsystems.rendering.slice.slice_count,
                                                )
                                                .range(1..=16),
                                            )
                                            .changed()
                                        {
                                            let count = ctx.subsystems.rendering.slice.slice_count;
                                            if ctx.subsystems.rendering.slice.active_slice_index
                                                >= count
                                            {
                                                ctx.subsystems.rendering.slice.active_slice_index =
                                                    count.saturating_sub(1);
                                            }
                                        }

                                        ui.label(
                                            RichText::new("Start:")
                                                .small()
                                                .color(p.text_secondary),
                                        );
                                        ui.spacing_mut().slider_width = 80.0;
                                        ui.add(
                                            egui::Slider::new(
                                                &mut ctx.subsystems.rendering.slice.start_norm,
                                                0.0..=1.0,
                                            )
                                            .fixed_decimals(2),
                                        );

                                        if ctx.subsystems.rendering.slice.slice_count > 1 {
                                            ui.label(
                                                RichText::new("Step:")
                                                    .small()
                                                    .color(p.text_secondary),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut ctx
                                                        .subsystems
                                                        .rendering
                                                        .slice
                                                        .spacing_norm,
                                                )
                                                .speed(0.01)
                                                .range(0.02..=0.50)
                                                .fixed_decimals(2),
                                            );
                                            if ui
                                                .small_button("Auto-Span")
                                                .on_hover_text(
                                                    "Distribute all slices evenly across the model",
                                                )
                                                .clicked()
                                            {
                                                ctx.subsystems.rendering.slice.fit_full_range();
                                            }
                                        }
                                    } else {
                                        for (ax_i, lbl) in [(0, "X"), (1, "Y"), (2, "Z")] {
                                            ui.label(
                                                RichText::new(lbl).small().color(p.text_secondary),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut ctx
                                                        .subsystems
                                                        .rendering
                                                        .slice
                                                        .orthogonal_pos_norm[ax_i],
                                                )
                                                .speed(0.01)
                                                .range(0.0..=1.0)
                                                .fixed_decimals(2),
                                            );
                                        }
                                    }

                                    ui.separator();
                                    ui.label(
                                        RichText::new("Layout:")
                                            .small()
                                            .color(p.text_secondary),
                                    );
                                    for lay in SliceLayoutMode::ALL {
                                        ui.selectable_value(
                                            &mut ctx.subsystems.rendering.slice.layout,
                                            lay,
                                            lay.label(),
                                        );
                                    }
                                }
                                ViewMode::Points => {
                                    ui.label(
                                        RichText::new("Point Size:")
                                            .small()
                                            .color(p.text_secondary),
                                    );
                                    ui.spacing_mut().slider_width = 90.0;
                                    ui.add(egui::Slider::new(
                                        &mut ctx.subsystems.rendering.point_size,
                                        1.0..=6.0,
                                    ));
                                }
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
                            });
                        });
                    });

                ui.separator();

                let avail_w = ui.available_width().max(320.0);
                let avail_h = ui.available_height().max(420.0);

                if let Some(model) = ctx.subsystems.rendering.loaded_model.clone() {
                    match ctx.subsystems.rendering.view_mode {
                        ViewMode::Mesh3D | ViewMode::Points => {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(avail_w, avail_h),
                                Sense::click_and_drag(),
                            );
                            handle_orbit_interactions(
                                ui,
                                &resp,
                                &mut ctx.subsystems.rendering.camera,
                            );
                            let painter = ui.painter_at(rect);
                            fill_viewport_bg(&painter, rect, p);
                            if ctx.subsystems.rendering.show_grid {
                                draw_ground_grid(
                                    &painter,
                                    rect,
                                    &ctx.subsystems.rendering.camera,
                                    &model,
                                    p,
                                );
                            }
                            if ctx.subsystems.rendering.view_mode == ViewMode::Mesh3D {
                                draw_model_3d(
                                    &painter,
                                    rect,
                                    &ctx.subsystems.rendering.camera,
                                    &model,
                                    ModelLayer::Mesh,
                                    ctx.subsystems.rendering.shading_mode,
                                    ctx.subsystems.rendering.point_size,
                                    p.is_dark,
                                );
                            } else {
                                draw_model_3d(
                                    &painter,
                                    rect,
                                    &ctx.subsystems.rendering.camera,
                                    &model,
                                    ModelLayer::PointCloud,
                                    ShadingMode::Points,
                                    ctx.subsystems.rendering.point_size,
                                    p.is_dark,
                                );
                            }
                            draw_axis_gizmo(&painter, rect, &ctx.subsystems.rendering.camera);
                        }
                        ViewMode::Slice => {
                            let stack =
                                compute_multi_slice_stack(&model, &ctx.subsystems.rendering.slice);
                            self.sync_slice_textures(ui.ctx(), &model, &stack);
                            let layout = ctx.subsystems.rendering.slice.layout;

                            match layout {
                                SliceLayoutMode::Stack3D => {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(avail_w, avail_h),
                                        Sense::click_and_drag(),
                                    );
                                    handle_orbit_interactions(
                                        ui,
                                        &resp,
                                        &mut ctx.subsystems.rendering.camera,
                                    );
                                    let painter = ui.painter_at(rect);
                                    fill_viewport_bg(&painter, rect, p);
                                    if ctx.subsystems.rendering.show_grid {
                                        draw_ground_grid(
                                            &painter,
                                            rect,
                                            &ctx.subsystems.rendering.camera,
                                            &model,
                                            p,
                                        );
                                    }
                                    draw_multi_slice_3d(
                                        &painter,
                                        rect,
                                        &ctx.subsystems.rendering.camera,
                                        &model,
                                        &ctx.subsystems.rendering.slice,
                                        &stack,
                                        ctx.subsystems.rendering.point_size,
                                        p,
                                    );
                                    if ctx.subsystems.rendering.slice.show_2d_profile {
                                        let active_idx = ctx
                                            .subsystems
                                            .rendering
                                            .slice
                                            .active_slice_index
                                            .min(stack.len().saturating_sub(1));
                                        if let Some(active_slice) = stack.get(active_idx) {
                                            let tex_id = self
                                                .slice_textures
                                                .get(active_idx)
                                                .map(|t| t.id());
                                            draw_active_slice_2d_inset(
                                                &painter,
                                                rect,
                                                &model,
                                                active_slice,
                                                tex_id,
                                                p,
                                            );
                                        }
                                    }
                                    draw_axis_gizmo(
                                        &painter,
                                        rect,
                                        &ctx.subsystems.rendering.camera,
                                    );
                                }
                                SliceLayoutMode::SplitGrid => {
                                    let left_w = (avail_w * 0.56).max(220.0);
                                    let right_w = (avail_w - left_w - 8.0).max(160.0);
                                    ui.horizontal(|ui| {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(left_w, avail_h),
                                            Sense::click_and_drag(),
                                        );
                                        handle_orbit_interactions(
                                            ui,
                                            &resp,
                                            &mut ctx.subsystems.rendering.camera,
                                        );
                                        let painter = ui.painter_at(rect);
                                        fill_viewport_bg(&painter, rect, p);
                                        if ctx.subsystems.rendering.show_grid {
                                            draw_ground_grid(
                                                &painter,
                                                rect,
                                                &ctx.subsystems.rendering.camera,
                                                &model,
                                                p,
                                            );
                                        }
                                        draw_multi_slice_3d(
                                            &painter,
                                            rect,
                                            &ctx.subsystems.rendering.camera,
                                            &model,
                                            &ctx.subsystems.rendering.slice,
                                            &stack,
                                            ctx.subsystems.rendering.point_size,
                                            p,
                                        );
                                        draw_axis_gizmo(
                                            &painter,
                                            rect,
                                            &ctx.subsystems.rendering.camera,
                                        );

                                        ui.allocate_ui(Vec2::new(right_w, avail_h), |ui| {
                                            render_slice_grid_panel(
                                                ui,
                                                &model,
                                                &stack,
                                                &self.slice_textures,
                                                &mut ctx
                                                    .subsystems
                                                    .rendering
                                                    .slice
                                                    .active_slice_index,
                                                avail_h,
                                                p,
                                            );
                                        });
                                    });
                                }
                                SliceLayoutMode::Filmstrip => {
                                    let strip_h = 166.0_f32;
                                    let top_h = (avail_h - strip_h - 6.0).max(220.0);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(avail_w, top_h),
                                        Sense::click_and_drag(),
                                    );
                                    handle_orbit_interactions(
                                        ui,
                                        &resp,
                                        &mut ctx.subsystems.rendering.camera,
                                    );
                                    let painter = ui.painter_at(rect);
                                    fill_viewport_bg(&painter, rect, p);
                                    if ctx.subsystems.rendering.show_grid {
                                        draw_ground_grid(
                                            &painter,
                                            rect,
                                            &ctx.subsystems.rendering.camera,
                                            &model,
                                            p,
                                        );
                                    }
                                    draw_multi_slice_3d(
                                        &painter,
                                        rect,
                                        &ctx.subsystems.rendering.camera,
                                        &model,
                                        &ctx.subsystems.rendering.slice,
                                        &stack,
                                        ctx.subsystems.rendering.point_size,
                                        p,
                                    );
                                    draw_axis_gizmo(
                                        &painter,
                                        rect,
                                        &ctx.subsystems.rendering.camera,
                                    );

                                    ui.separator();
                                    render_slice_filmstrip_panel(
                                        ui,
                                        &model,
                                        &stack,
                                        &self.slice_textures,
                                        &mut ctx.subsystems.rendering.slice.active_slice_index,
                                        strip_h,
                                        p,
                                    );
                                }
                            }
                        }
                    }
                } else {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(avail_w, avail_h), Sense::hover());
                    let painter = ui.painter_at(rect);
                    fill_viewport_bg(&painter, rect, p);

                    let center_rect = Rect::from_center_size(
                        rect.center(),
                        Vec2::new(430.0_f32.min(rect.width() - 24.0), 196.0),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(center_rect));
                    child.vertical_centered(|ui| {
                        empty_state(
                            ui,
                            "viewer3d",
                            "No 3D Model Loaded",
                            "Load a scan dataset above or choose an opaque tomographic preset to inspect 3D, Multi-Slice, and Points views.",
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Load Solid Cube").clicked() {
                                ctx.events.publish(AppEvent::LoadPresetModelRequested {
                                    preset_id: "cube".to_string(),
                                });
                            }
                            if ui.button("Load Human Brain (MRI)").clicked() {
                                ctx.events.publish(AppEvent::LoadPresetModelRequested {
                                    preset_id: "human_brain".to_string(),
                                });
                            }
                            if ui.button("Load CT Phantom").clicked() {
                                ctx.events.publish(AppEvent::LoadPresetModelRequested {
                                    preset_id: "ct_phantom".to_string(),
                                });
                            }
                        });
                    });
                }
            });
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);

        ui.label(RichText::new("Viewport Display").strong());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("View Mode:");
            let cur = ctx.subsystems.rendering.view_mode;
            for mode in ViewMode::ALL {
                if ui.selectable_label(cur == mode, mode.label()).clicked() {
                    ctx.subsystems.rendering.set_view_mode(mode);
                }
            }
        });
        ui.checkbox(&mut ctx.subsystems.rendering.show_grid, "Show Reference Grid");
        ui.horizontal(|ui| {
            ui.label("Point Size:");
            ui.add(egui::Slider::new(&mut ctx.subsystems.rendering.point_size, 1.0..=6.0));
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Multi-Slice Tomography").strong());
        ui.add_space(4.0);

        egui::ComboBox::from_id_salt("inspector_slice_plane_mode")
            .selected_text(ctx.subsystems.rendering.slice.plane_mode.label())
            .show_ui(ui, |ui| {
                for pm in SlicePlaneMode::ALL {
                    if ui
                        .selectable_value(
                            &mut ctx.subsystems.rendering.slice.plane_mode,
                            pm,
                            pm.label(),
                        )
                        .clicked()
                    {
                        let max_idx = ctx
                            .subsystems
                            .rendering
                            .slice
                            .resolved_planes()
                            .len()
                            .saturating_sub(1);
                        ctx.subsystems.rendering.slice.active_slice_index = ctx
                            .subsystems
                            .rendering
                            .slice
                            .active_slice_index
                            .min(max_idx);
                    }
                }
            });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Layout:");
            for lay in SliceLayoutMode::ALL {
                ui.selectable_value(
                    &mut ctx.subsystems.rendering.slice.layout,
                    lay,
                    lay.label(),
                );
            }
        });

        match ctx.subsystems.rendering.slice.plane_mode {
            SlicePlaneMode::Parallel(_) => {
                ui.horizontal(|ui| {
                    ui.label("Slice Count:");
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut ctx.subsystems.rendering.slice.slice_count,
                                1..=16,
                            ),
                        )
                        .changed()
                    {
                        let c = ctx.subsystems.rendering.slice.slice_count;
                        ctx.subsystems.rendering.slice.active_slice_index = ctx
                            .subsystems
                            .rendering
                            .slice
                            .active_slice_index
                            .min(c.saturating_sub(1));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Start Pos:");
                    ui.add(
                        egui::Slider::new(
                            &mut ctx.subsystems.rendering.slice.start_norm,
                            0.0..=1.0,
                        )
                        .fixed_decimals(2),
                    );
                });
                if ctx.subsystems.rendering.slice.slice_count > 1 {
                    ui.horizontal(|ui| {
                        ui.label("Spacing:");
                        ui.add(
                            egui::Slider::new(
                                &mut ctx.subsystems.rendering.slice.spacing_norm,
                                0.02..=0.50,
                            )
                            .fixed_decimals(2),
                        );
                        if ui
                            .small_button("Span")
                            .on_hover_text("Evenly distribute slices across [8%..92%]")
                            .clicked()
                        {
                            ctx.subsystems.rendering.slice.fit_full_range();
                        }
                    });
                }
            }
            SlicePlaneMode::OrthogonalXyz => {
                for (ax_i, lbl) in [(0, "X (Sagittal):"), (1, "Y (Axial):"), (2, "Z (Coronal):")] {
                    ui.horizontal(|ui| {
                        ui.label(lbl);
                        ui.add(
                            egui::Slider::new(
                                &mut ctx.subsystems.rendering.slice.orthogonal_pos_norm[ax_i],
                                0.0..=1.0,
                            )
                            .fixed_decimals(2),
                        );
                    });
                }
            }
        }

        let total_slices = ctx.subsystems.rendering.slice.resolved_planes().len().max(1);
        if total_slices > 1 {
            let mut active_1based =
                (ctx.subsystems.rendering.slice.active_slice_index + 1).min(total_slices);
            ui.horizontal(|ui| {
                ui.label("Active Slice:");
                if ui
                    .add(egui::Slider::new(&mut active_1based, 1..=total_slices))
                    .changed()
                {
                    ctx.subsystems.rendering.slice.active_slice_index = active_1based - 1;
                }
            });
        }

        ui.horizontal(|ui| {
            ui.label("3D Opacity:");
            ui.add(
                egui::Slider::new(
                    &mut ctx.subsystems.rendering.slice.slice_opacity,
                    0.15..=1.0,
                )
                .fixed_decimals(2),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Point Band:");
            ui.add(
                egui::Slider::new(
                    &mut ctx.subsystems.rendering.slice.band_thickness,
                    0.01..=0.25,
                )
                .fixed_decimals(2),
            );
        });
        ui.checkbox(
            &mut ctx.subsystems.rendering.slice.show_clipped_body,
            "Show Opaque Clipped 3D Body",
        );
        if ctx.subsystems.rendering.slice.layout == SliceLayoutMode::Stack3D {
            ui.checkbox(
                &mut ctx.subsystems.rendering.slice.show_2d_profile,
                "Show Active 2D Slice Inset",
            );
        }

        if let Some(model) = &ctx.subsystems.rendering.loaded_model {
            let stack = compute_multi_slice_stack(model, &ctx.subsystems.rendering.slice);
            let active_idx = ctx
                .subsystems
                .rendering
                .slice
                .active_slice_index
                .min(stack.len().saturating_sub(1));
            if let Some(active) = stack.get(active_idx) {
                let (_, _, u_lbl, v_lbl) = active.axis.orthogonal_axes();
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Active {} ({:.0}%): {} segs | {} pts",
                        active.label,
                        active.position_norm * 100.0,
                        active.segments.len(),
                        active.sliced_points.len()
                    ))
                    .small()
                    .color(p.text_secondary),
                );
                if let Some((w2d, h2d)) = active.profile_extents_2d {
                    ui.label(
                        RichText::new(format!(
                            "Active Section ({u_lbl}×{v_lbl}): {w2d:.3} × {h2d:.3}"
                        ))
                        .small()
                        .color(p.accent),
                    );
                }
            }
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Preset Scan Models").strong());
        ui.add_space(4.0);
        if let Some(desc) = ctx.subsystems.presets.selected_preset().cloned() {
            ui.label(
                RichText::new(&desc.description)
                    .small()
                    .color(p.text_secondary),
            );
            ui.add_space(4.0);
            if ui.button(format!("Load {}", desc.name)).clicked() {
                ctx.events.publish(AppEvent::LoadPresetModelRequested {
                    preset_id: desc.id,
                });
            }
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Reconstruction Options").strong());
        ui.add_space(6.0);
        egui::ComboBox::from_label("Pipeline")
            .selected_text(ctx.subsystems.reconstruction.pipeline.label())
            .show_ui(ui, |ui| {
                for pipe in ReconstructionPipeline::ALL {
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
        );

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
                    "Mesh: {} verts / {} tris ({})",
                    model.mesh_vertices.len(),
                    model.mesh_triangles.len(),
                    if model.closed_surface {
                        "opaque closed"
                    } else {
                        "opaque surface"
                    }
                ))
                .small()
                .color(p.text_secondary),
            );
            if let Some(vol) = &model.volume {
                ui.label(
                    RichText::new(format!(
                        "Tomographic Volume: {}×{}×{} voxels",
                        vol.dims[0], vol.dims[1], vol.dims[2]
                    ))
                    .small()
                    .color(p.success),
                );
            }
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
                RichText::new(format!(
                    "Duration: {:.2}s ({})",
                    report.elapsed_seconds, report.mesh_method
                ))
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

fn fill_viewport_bg(painter: &egui::Painter, rect: Rect, p: ThemePalette) {
    let bg = if p.is_dark {
        Color32::from_rgb(0x0B, 0x11, 0x20)
    } else {
        Color32::from_rgb(0xF8, 0xFA, 0xFC)
    };
    painter.rect_filled(rect, 0.0, bg);
}

fn handle_orbit_interactions(ui: &egui::Ui, resp: &egui::Response, cam: &mut OrbitCamera) {
    if resp.dragged_by(egui::PointerButton::Primary) {
        let delta = resp.drag_delta();
        if ui.input(|i| i.modifiers.shift) {
            pan_camera(cam, delta);
        } else {
            cam.yaw -= delta.x * 0.008;
            cam.pitch = (cam.pitch + delta.y * 0.008).clamp(-1.45, 1.45);
        }
    }
    if resp.dragged_by(egui::PointerButton::Secondary)
        || resp.dragged_by(egui::PointerButton::Middle)
    {
        pan_camera(cam, resp.drag_delta());
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let factor = (1.0 - scroll * 0.0018).clamp(0.7, 1.3);
            cam.distance = (cam.distance * factor).clamp(0.05, 500.0);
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
        let verts: &[Point3D] = if !model.points.is_empty() && layer == ModelLayer::PointCloud {
            &model.points
        } else if !model.mesh_vertices.is_empty() {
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

    let projected_verts: Vec<Option<(Pos2, f32)>> = model
        .mesh_vertices
        .iter()
        .map(|v| cam.project(v.pos, rect))
        .collect();

    let eye = cam.eye_position();
    let (_, _, fwd) = cam.basis();
    let light_dir = [-fwd[0], -fwd[1], -fwd[2]];
    let cull_backfaces = model.closed_surface && shading == ShadingMode::Solid;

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

        if cull_backfaces {
            let to_eye = [
                eye[0] - v0.pos[0],
                eye[1] - v0.pos[1],
                eye[2] - v0.pos[2],
            ];
            if nx * to_eye[0] + ny * to_eye[1] + nz * to_eye[2] <= 0.0 {
                continue;
            }
        }

        let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
        let ndotl = ((nx * light_dir[0] + ny * light_dir[1] + nz * light_dir[2]) / nlen).abs();
        let shade = 0.38 + 0.62 * ndotl;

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
                // Opaque RGB fill + matching 0.65px seam-sealing stroke prevents anti-aliased edge cracks.
                painter.add(Shape::convex_polygon(
                    tri.pts.to_vec(),
                    tri.fill,
                    Stroke::new(0.65_f32, tri.fill),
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

enum DepthPrim3D {
    Poly {
        pts: Vec<Pos2>,
        depth: f32,
        fill: Color32,
        stroke: Stroke,
    },
    Line {
        a: Pos2,
        b: Pos2,
        depth: f32,
        stroke: Stroke,
    },
    Point {
        pos: Pos2,
        depth: f32,
        radius: f32,
        color: Color32,
    },
}

impl DepthPrim3D {
    fn depth(&self) -> f32 {
        match self {
            Self::Poly { depth, .. } | Self::Line { depth, .. } | Self::Point { depth, .. } => {
                *depth
            }
        }
    }
}

/// Renders the multi-slice 3D tomographic stack (parallel planes or orthogonal XYZ planes)
/// with depth-sorted volumetric slab cells, contour outlines, and active-slice highlight.
#[allow(clippy::too_many_arguments)]
fn draw_multi_slice_3d(
    painter: &egui::Painter,
    rect: Rect,
    cam: &OrbitCamera,
    model: &LoadedModel3D,
    slice_cfg: &SliceSettings,
    stack: &[TomographicSlice],
    point_size: f32,
    p: ThemePalette,
) {
    let mut prims: Vec<DepthPrim3D> = Vec::new();
    let active_idx = slice_cfg
        .active_slice_index
        .min(stack.len().saturating_sub(1));

    // 1. Optional opaque clipped 3D body behind the active slice plane.
    if slice_cfg.show_clipped_body {
        if let Some(active) = stack.get(active_idx) {
            let ax = active.axis.index();
            let plane_val = active.plane_coord;

            if !model.mesh_triangles.is_empty() {
                let projected_verts: Vec<Option<(Pos2, f32)>> = model
                    .mesh_vertices
                    .iter()
                    .map(|v| cam.project(v.pos, rect))
                    .collect();
                let (_, _, fwd) = cam.basis();
                let light_dir = [-fwd[0], -fwd[1], -fwd[2]];

                for &[i0, i1, i2] in &model.mesh_triangles {
                    let (Some(v0), Some(v1), Some(v2)) = (
                        model.mesh_vertices.get(i0 as usize),
                        model.mesh_vertices.get(i1 as usize),
                        model.mesh_vertices.get(i2 as usize),
                    ) else {
                        continue;
                    };
                    let c_ax = (v0.pos[ax] + v1.pos[ax] + v2.pos[ax]) / 3.0;
                    if c_ax > plane_val {
                        continue;
                    }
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
                    let ndotl =
                        ((nx * light_dir[0] + ny * light_dir[1] + nz * light_dir[2]) / nlen).abs();
                    let shade = 0.36 + 0.64 * ndotl;

                    let r = ((v0.color[0] as f32 + v1.color[0] as f32 + v2.color[0] as f32) / 3.0
                        * shade)
                        .clamp(0.0, 255.0) as u8;
                    let g = ((v0.color[1] as f32 + v1.color[1] as f32 + v2.color[1] as f32) / 3.0
                        * shade)
                        .clamp(0.0, 255.0) as u8;
                    let b = ((v0.color[2] as f32 + v1.color[2] as f32 + v2.color[2] as f32) / 3.0
                        * shade)
                        .clamp(0.0, 255.0) as u8;
                    let fill = Color32::from_rgb(r, g, b);
                    prims.push(DepthPrim3D::Poly {
                        pts: vec![p0, p1, p2],
                        depth: (d0 + d1 + d2) / 3.0,
                        fill,
                        stroke: Stroke::new(0.6_f32, fill),
                    });
                }
            }
        }
    }

    let base_alpha = (slice_cfg.slice_opacity.clamp(0.15, 1.0) * 255.0).round() as u8;
    let active_highlight = if p.is_dark {
        Color32::from_rgb(0xFB, 0xBF, 0x24)
    } else {
        Color32::from_rgb(0xD9, 0x77, 0x06)
    };
    let inactive_border = if p.is_dark {
        Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 120)
    } else {
        Color32::from_rgba_unmultiplied(0x25, 0x63, 0xEB, 110)
    };

    // 2. Build 3D tomographic plane quads, voxel cells, and contours for every slice in `stack`.
    let grid_3d_res: usize = if stack.len() > 8 { 16 } else { 22 };

    for s in stack {
        let ax = s.axis.index();
        let (u_ax, v_ax, _, _) = s.axis.orthogonal_axes();
        let pad_u = ((model.bounds_max[u_ax] - model.bounds_min[u_ax]) * 0.10).max(0.05);
        let pad_v = ((model.bounds_max[v_ax] - model.bounds_min[v_ax]) * 0.10).max(0.05);
        let u0 = model.bounds_min[u_ax] - pad_u;
        let u1 = model.bounds_max[u_ax] + pad_u;
        let v0 = model.bounds_min[v_ax] - pad_v;
        let v1 = model.bounds_max[v_ax] + pad_v;

        let make_pt = |u: f32, v: f32| -> [f32; 3] {
            let mut pt = [0.0_f32; 3];
            pt[ax] = s.plane_coord;
            pt[u_ax] = u;
            pt[v_ax] = v;
            pt
        };

        // Frame border around the slice plane
        let corners = [
            make_pt(u0, v0),
            make_pt(u1, v0),
            make_pt(u1, v1),
            make_pt(u0, v1),
        ];
        let proj_corners: Vec<(Pos2, f32)> = corners
            .iter()
            .filter_map(|&c| cam.project(c, rect))
            .collect();
        if proj_corners.len() == 4 {
            let frame_stroke = if s.is_active {
                Stroke::new(2.2_f32, active_highlight)
            } else {
                Stroke::new(1.0_f32, inactive_border)
            };
            if model.volume.is_none() {
                let card_fill = if s.is_active {
                    Color32::from_rgba_unmultiplied(0xFB, 0xBF, 0x24, 24)
                } else {
                    Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 14)
                };
                let avg_d = proj_corners.iter().map(|c| c.1).sum::<f32>() * 0.25;
                prims.push(DepthPrim3D::Poly {
                    pts: proj_corners.iter().map(|c| c.0).collect(),
                    depth: avg_d + 0.002,
                    fill: card_fill,
                    stroke: Stroke::NONE,
                });
            }
            for k in 0..4 {
                let (a, da) = proj_corners[k];
                let (b, db) = proj_corners[(k + 1) % 4];
                prims.push(DepthPrim3D::Line {
                    a,
                    b,
                    depth: (da + db) * 0.5,
                    stroke: frame_stroke,
                });
            }
        }

        // Volumetric tomographic interior cells in 3D space
        if let Some(vol) = &model.volume {
            let mu0 = model.bounds_min[u_ax];
            let mu1 = model.bounds_max[u_ax];
            let mv0 = model.bounds_min[v_ax];
            let mv1 = model.bounds_max[v_ax];
            let du = (mu1 - mu0) / grid_3d_res as f32;
            let dv = (mv1 - mv0) / grid_3d_res as f32;
            let cell_alpha = if s.is_active {
                base_alpha.saturating_add(25)
            } else {
                base_alpha
            };

            for iv in 0..grid_3d_res {
                let cv0 = mv0 + iv as f32 * dv;
                let cv1 = cv0 + dv;
                let cv_mid = (cv0 + cv1) * 0.5;
                for iu in 0..grid_3d_res {
                    let cu0 = mu0 + iu as f32 * du;
                    let cu1 = cu0 + du;
                    let cu_mid = (cu0 + cu1) * 0.5;

                    let sample = vol.sample_trilinear(make_pt(cu_mid, cv_mid));
                    if sample[3] < 24 {
                        continue;
                    }
                    let (Some((p0, d0)), Some((p1, d1)), Some((p2, d2)), Some((p3, d3))) = (
                        cam.project(make_pt(cu0, cv0), rect),
                        cam.project(make_pt(cu1, cv0), rect),
                        cam.project(make_pt(cu1, cv1), rect),
                        cam.project(make_pt(cu0, cv1), rect),
                    ) else {
                        continue;
                    };

                    let eff_a = ((sample[3] as u16 * cell_alpha as u16) / 255) as u8;
                    let fill = if eff_a == 255 {
                        Color32::from_rgb(sample[0], sample[1], sample[2])
                    } else {
                        Color32::from_rgba_unmultiplied(sample[0], sample[1], sample[2], eff_a)
                    };
                    let seam = if eff_a == 255 {
                        Stroke::new(0.45_f32, fill)
                    } else {
                        Stroke::NONE
                    };
                    prims.push(DepthPrim3D::Poly {
                        pts: vec![p0, p1, p2, p3],
                        depth: (d0 + d1 + d2 + d3) * 0.25,
                        fill,
                        stroke: seam,
                    });
                }
            }
        }

        // Exact mesh intersection contour lines (or point slab fallback)
        if !s.segments.is_empty() {
            for seg in &s.segments {
                if let (Some((a, da)), Some((b, db))) =
                    (cam.project(seg.start, rect), cam.project(seg.end, rect))
                {
                    let stroke = if s.is_active {
                        Stroke::new(2.5_f32, active_highlight)
                    } else {
                        let col = Color32::from_rgba_unmultiplied(
                            seg.color[0],
                            seg.color[1],
                            seg.color[2],
                            base_alpha.max(150),
                        );
                        Stroke::new(1.5_f32, col)
                    };
                    prims.push(DepthPrim3D::Line {
                        a,
                        b,
                        depth: (da + db) * 0.5 - 0.0015,
                        stroke,
                    });
                }
            }
        } else {
            for pt in &s.sliced_points {
                if let Some((pos, depth)) = cam.project(pt.pos, rect) {
                    if rect.contains(pos) {
                        let col = if s.is_active {
                            active_highlight
                        } else {
                            Color32::from_rgba_unmultiplied(
                                pt.color[0],
                                pt.color[1],
                                pt.color[2],
                                base_alpha.max(150),
                            )
                        };
                        prims.push(DepthPrim3D::Point {
                            pos,
                            depth: depth - 0.001,
                            radius: if s.is_active {
                                (point_size + 0.8).max(2.2)
                            } else {
                                point_size.max(1.5)
                            },
                            color: col,
                        });
                    }
                }
            }
        }
    }

    prims.sort_by(|a, b| b.depth().total_cmp(&a.depth()));
    for prim in prims {
        match prim {
            DepthPrim3D::Poly {
                pts, fill, stroke, ..
            } => {
                painter.add(Shape::convex_polygon(pts, fill, stroke));
            }
            DepthPrim3D::Line { a, b, stroke, .. } => {
                painter.line_segment([a, b], stroke);
            }
            DepthPrim3D::Point {
                pos, radius, color, ..
            } => {
                painter.circle_filled(pos, radius, color);
            }
        }
    }
}

/// Renders the right-hand 2D Multi-Slice Tomographic Grid panel with click-to-select active slice.
fn render_slice_grid_panel(
    ui: &mut egui::Ui,
    model: &LoadedModel3D,
    stack: &[TomographicSlice],
    textures: &[egui::TextureHandle],
    active_slice_index: &mut usize,
    panel_height: f32,
    p: ThemePalette,
) {
    egui::Frame::new()
        .fill(p.bg_sidebar)
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_height(panel_height - 16.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Tomographic Slices ({})", stack.len()))
                        .small()
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Click card to highlight")
                            .small()
                            .color(p.text_secondary),
                    );
                });
            });
            ui.add_space(4.0);

            let cols: usize = if stack.len() <= 2 {
                1
            } else if stack.len() <= 6 {
                2
            } else {
                3
            };
            let avail_w = ui.available_width().max(120.0);
            let card_w = ((avail_w - (cols.saturating_sub(1) as f32) * 6.0) / cols as f32)
                .clamp(92.0, 210.0);
            let card_h = (card_w + 26.0).clamp(118.0, 220.0);

            egui::ScrollArea::vertical()
                .max_height((panel_height - 44.0).max(120.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for chunk in stack.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for s in chunk {
                                let tex_id = textures.get(s.index).map(|t| t.id());
                                if render_single_slice_card(
                                    ui,
                                    model,
                                    s,
                                    tex_id,
                                    Vec2::new(card_w, card_h),
                                    p,
                                ) {
                                    *active_slice_index = s.index;
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
        });
}

/// Renders the bottom horizontal scrollable Tomographic Filmstrip dock.
fn render_slice_filmstrip_panel(
    ui: &mut egui::Ui,
    model: &LoadedModel3D,
    stack: &[TomographicSlice],
    textures: &[egui::TextureHandle],
    active_slice_index: &mut usize,
    strip_height: f32,
    p: ThemePalette,
) {
    egui::Frame::new()
        .fill(p.bg_sidebar)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_height(strip_height - 12.0);
            egui::ScrollArea::horizontal()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for s in stack {
                            let tex_id = textures.get(s.index).map(|t| t.id());
                            if render_single_slice_card(
                                ui,
                                model,
                                s,
                                tex_id,
                                Vec2::new(134.0, strip_height - 20.0),
                                p,
                            ) {
                                *active_slice_index = s.index;
                            }
                        }
                    });
                });
        });
}

/// Draws a single clickable 2D tomographic slice card (returns `true` when clicked).
fn render_single_slice_card(
    ui: &mut egui::Ui,
    model: &LoadedModel3D,
    slice_item: &TomographicSlice,
    tex_id: Option<egui::TextureId>,
    size: Vec2,
    p: ThemePalette,
) -> bool {
    let (card_rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(card_rect);

    let active_col = if p.is_dark {
        Color32::from_rgb(0xFB, 0xBF, 0x24)
    } else {
        Color32::from_rgb(0xD9, 0x77, 0x06)
    };
    let border_stroke = if slice_item.is_active {
        Stroke::new(2.0_f32, active_col)
    } else if resp.hovered() {
        Stroke::new(1.3_f32, p.accent)
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    let card_bg = if p.is_dark {
        Color32::from_rgb(0x0F, 0x17, 0x2A)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    };

    painter.rect(
        card_rect,
        CornerRadius::same(5),
        card_bg,
        border_stroke,
        egui::StrokeKind::Inside,
    );

    let title_col = if slice_item.is_active {
        active_col
    } else {
        p.text_primary
    };
    painter.text(
        Pos2::new(card_rect.left() + 7.0, card_rect.top() + 11.0),
        egui::Align2::LEFT_CENTER,
        &slice_item.label,
        egui::FontId::monospace(10.0),
        title_col,
    );

    let plot_rect = Rect::from_min_max(
        Pos2::new(card_rect.left() + 6.0, card_rect.top() + 21.0),
        Pos2::new(card_rect.right() - 6.0, card_rect.bottom() - 6.0),
    );
    draw_2d_slice_plot(&painter, plot_rect, model, slice_item, tex_id, p);

    resp.clicked()
}

/// Draws the 2D orthographic tomographic cross-section plot inside `plot_rect`.
fn draw_2d_slice_plot(
    painter: &egui::Painter,
    plot_rect: Rect,
    model: &LoadedModel3D,
    slice_item: &TomographicSlice,
    tex_id: Option<egui::TextureId>,
    p: ThemePalette,
) {
    let plot_bg = if p.is_dark {
        Color32::from_rgb(0x09, 0x0D, 0x16)
    } else {
        Color32::from_rgb(0xF1, 0xF5, 0xF9)
    };
    painter.rect_filled(plot_rect, CornerRadius::same(3), plot_bg);

    let side = plot_rect.width().min(plot_rect.height());
    let square_rect = Rect::from_center_size(plot_rect.center(), Vec2::splat(side));

    if let Some(tid) = tex_id {
        painter.image(
            tid,
            square_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    let (u_ax, v_ax, _, _) = slice_item.axis.orthogonal_axes();
    let u_min = model.bounds_min[u_ax];
    let u_max = model.bounds_max[u_ax];
    let v_min = model.bounds_min[v_ax];
    let v_max = model.bounds_max[v_ax];
    let span = (u_max - u_min).max(v_max - v_min).max(1e-4) * 1.12;
    let u_mid = (u_min + u_max) * 0.5;
    let v_mid = (v_min + v_max) * 0.5;
    let scale = side / span;

    let map_2d = |pt: [f32; 3]| -> Pos2 {
        let sx = square_rect.center().x + (pt[u_ax] - u_mid) * scale;
        let sy = square_rect.center().y - (pt[v_ax] - v_mid) * scale;
        Pos2::new(sx, sy)
    };

    let cross_stroke = Stroke::new(
        0.6_f32,
        Color32::from_rgba_unmultiplied(128, 138, 156, 45),
    );
    painter.line_segment(
        [
            Pos2::new(plot_rect.left() + 3.0, plot_rect.center().y),
            Pos2::new(plot_rect.right() - 3.0, plot_rect.center().y),
        ],
        cross_stroke,
    );
    painter.line_segment(
        [
            Pos2::new(plot_rect.center().x, plot_rect.top() + 3.0),
            Pos2::new(plot_rect.center().x, plot_rect.bottom() - 3.0),
        ],
        cross_stroke,
    );

    if !slice_item.segments.is_empty() {
        for seg in &slice_item.segments {
            let a = map_2d(seg.start);
            let b = map_2d(seg.end);
            let seg_col = if tex_id.is_some() {
                Color32::from_rgba_unmultiplied(seg.color[0], seg.color[1], seg.color[2], 210)
            } else {
                Color32::from_rgb(seg.color[0], seg.color[1], seg.color[2])
            };
            painter.line_segment([a, b], Stroke::new(1.8_f32, seg_col));
        }
    } else if tex_id.is_none() {
        let fallback_col = if p.is_dark {
            Color32::from_rgb(0xFB, 0xBF, 0x24)
        } else {
            Color32::from_rgb(0xD9, 0x77, 0x06)
        };
        for pt in &slice_item.sliced_points {
            let pos = map_2d(pt.pos);
            if plot_rect.contains(pos) {
                painter.circle_filled(pos, 1.6, fallback_col);
            }
        }
    }

    painter.rect_stroke(
        plot_rect,
        CornerRadius::same(3),
        Stroke::new(0.8_f32, p.border),
        egui::StrokeKind::Inside,
    );
}

/// Renders the active slice 2D overlay card in the top-right corner when in `Stack3D` layout.
fn draw_active_slice_2d_inset(
    painter: &egui::Painter,
    viewport_rect: Rect,
    model: &LoadedModel3D,
    active_slice: &TomographicSlice,
    tex_id: Option<egui::TextureId>,
    p: ThemePalette,
) {
    if viewport_rect.width() < 260.0 || viewport_rect.height() < 240.0 {
        return;
    }
    let card_size = Vec2::new(182.0, 190.0);
    let card_rect = Rect::from_min_size(
        Pos2::new(
            viewport_rect.right() - card_size.x - 12.0,
            viewport_rect.top() + 12.0,
        ),
        card_size,
    );

    let card_bg = if p.is_dark {
        Color32::from_rgb(0x11, 0x18, 0x27)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    };
    let active_col = if p.is_dark {
        Color32::from_rgb(0xFB, 0xBF, 0x24)
    } else {
        Color32::from_rgb(0xD9, 0x77, 0x06)
    };
    painter.rect(
        card_rect,
        CornerRadius::same(6),
        card_bg,
        Stroke::new(1.5_f32, active_col),
        egui::StrokeKind::Inside,
    );

    painter.text(
        Pos2::new(card_rect.left() + 10.0, card_rect.top() + 13.0),
        egui::Align2::LEFT_CENTER,
        format!("Active {}", active_slice.label),
        egui::FontId::proportional(11.5),
        active_col,
    );

    let plot_rect = Rect::from_min_max(
        Pos2::new(card_rect.left() + 10.0, card_rect.top() + 25.0),
        Pos2::new(card_rect.right() - 10.0, card_rect.bottom() - 22.0),
    );
    draw_2d_slice_plot(painter, plot_rect, model, active_slice, tex_id, p);

    let (_, _, u_lbl, v_lbl) = active_slice.axis.orthogonal_axes();
    let footer = if let Some((w2d, h2d)) = active_slice.profile_extents_2d {
        format!("{u_lbl}×{v_lbl}: {w2d:.2} × {h2d:.2}")
    } else {
        format!("Axes: {u_lbl} / {v_lbl}")
    };
    painter.text(
        Pos2::new(card_rect.left() + 10.0, card_rect.bottom() - 10.0),
        egui::Align2::LEFT_CENTER,
        footer,
        egui::FontId::monospace(10.0),
        p.text_secondary,
    );
}
