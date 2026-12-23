use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use egui::{CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::core::app_state::{ConfirmAction, ConfirmDialogState, PythonEngineStatus};
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::subsystems::reconstruction::{
    MeshMethod, ReconstructionPipeline, ReconstructionStage,
};
use crate::subsystems::scanning::{
    load_ppm_thumbnail, AutoTurntableState, ScanMode, ScanSessionStatus,
};
use crate::ui::components::camera_view::{
    render_expanded_camera_modal, render_interactive_camera_image,
};
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::error_state::error_state;
use crate::ui::components::loading_state::loading_state;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::components::turntable_controls::render_turntable_controls;
use crate::ui::theme::ThemePalette;

#[derive(Default)]
pub struct ScannerModule {
    live_texture: Option<egui::TextureHandle>,
    drag_start: Option<egui::Pos2>,
    thumbnails: HashMap<String, egui::TextureHandle>,
}

impl ScannerModule {
    fn guidance_step(frame_count: usize) -> (&'static str, &'static str) {
        match frame_count {
            0 => (
                "Step 1: Front Eye-Level View",
                "Center the object in frame with even lighting and capture your first view.",
            ),
            1..=7 => (
                "Step 2: Rotate ~30–45° Around Eye Level",
                "Turn the object smoothly after each shot until you complete a full 360° ring (~8–12 views).",
            ),
            8..=15 => (
                "Step 3: Capture Elevated Ring (~30–45° Above)",
                "Raise the camera or tilt view downward and capture overlapping shots around the object.",
            ),
            _ => (
                "Step 4: Fill Missing Angles & Finish",
                "Add any lower or detail shots for occluded surfaces, then click 'Finish & Save Dataset'.",
            ),
        }
    }

    fn ensure_thumbnail(
        &mut self,
        egui_ctx: &egui::Context,
        frame_id: &str,
        thumb_path: &str,
    ) -> Option<egui::TextureId> {
        if let Some(handle) = self.thumbnails.get(frame_id) {
            return Some(handle.id());
        }
        let img = load_ppm_thumbnail(Path::new(thumb_path))?;
        let handle = egui_ctx.load_texture(
            format!("scan_thumb_{frame_id}"),
            img,
            egui::TextureOptions::LINEAR,
        );
        let id = handle.id();
        self.thumbnails.insert(frame_id.to_string(), handle);
        Some(id)
    }
}

impl AppModule for ScannerModule {
    fn id(&self) -> &str {
        module_ids::SCANNER
    }

    fn title(&self) -> &str {
        "Scanner"
    }

    fn icon(&self) -> &str {
        "scanner"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::Primary
    }

    fn description(&self) -> &str {
        "Multi-view photogrammetry capture workflow with manual rotation guidance and automatic interval capture."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_event(&mut self, event: &AppEvent, _ctx: &mut ModuleContext<'_>) {
        match event {
            AppEvent::ScanSessionStarted { .. } | AppEvent::ScanSessionCancelled => {
                self.thumbnails.clear();
            }
            AppEvent::ScanFrameDeleted { frame_id } => {
                self.thumbnails.remove(frame_id);
            }
            AppEvent::CameraStopped | AppEvent::CameraDisconnected(_) => {
                self.live_texture = None;
            }
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        let cam_connected = ctx.state.camera_status.is_connected();
        let engine_ready = matches!(ctx.state.python_status, PythonEngineStatus::Ready { .. });

        // Update live preview texture while camera is connected.
        if cam_connected {
            if let Some(frame) = ctx.subsystems.camera.take_latest_frame() {
                let image = egui::ColorImage::from_rgb([frame.width, frame.height], &frame.rgb);
                match &mut self.live_texture {
                    Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                    None => {
                        self.live_texture = Some(ui.ctx().load_texture(
                            "scanner_live_preview",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
            }
        } else if self.live_texture.is_some() {
            self.live_texture = None;
        }

        let (badge_label, badge_tone) = match &ctx.subsystems.scanning.status {
            ScanSessionStatus::Idle => ("Ready", BadgeTone::Neutral),
            ScanSessionStatus::Starting => ("Starting...", BadgeTone::Accent),
            ScanSessionStatus::Active => ("Session Active", BadgeTone::Success),
            ScanSessionStatus::Completed { .. } => ("Dataset Saved", BadgeTone::Accent),
        };

        panel_header(
            ui,
            self.title(),
            self.description(),
            Some((badge_label, badge_tone)),
        );

        // Spacebar shortcut to capture frame during an active scan session.
        if ctx.subsystems.scanning.is_active()
            && cam_connected
            && !ctx.subsystems.scanning.capture_in_flight
            && !ui.ctx().wants_keyboard_input()
            && ui.input(|i| i.key_pressed(egui::Key::Space))
        {
            ctx.events.publish(AppEvent::CaptureFrameRequested);
        }

        // Top session control bar
        egui::Frame::new()
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                match ctx.subsystems.scanning.status.clone() {
                    ScanSessionStatus::Idle => {
                        ui.horizontal_wrapped(|ui| {
                            let can_start = cam_connected
                                && engine_ready
                                && ctx.subsystems.scanning.selected_mode.is_implemented();
                            let start_btn = egui::Button::new(
                                RichText::new("START SCAN")
                                    .size(15.0)
                                    .strong()
                                    .color(if can_start {
                                        egui::Color32::WHITE
                                    } else {
                                        p.text_secondary
                                    }),
                            )
                            .fill(if can_start { p.accent } else { p.bg_secondary })
                            .min_size(Vec2::new(155.0, 38.0));

                            if ui
                                .add_enabled(can_start, start_btn)
                                .on_disabled_hover_text(
                                    "Connect and start a camera in Camera Studio first.",
                                )
                                .clicked()
                            {
                                ctx.events.publish(AppEvent::StartScanSessionRequested);
                            }

                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Mode: {}",
                                        ctx.subsystems.scanning.selected_mode.label()
                                    ))
                                    .strong(),
                                );
                                if cam_connected {
                                    ui.label(
                                        RichText::new(
                                            "Camera connected. Click START SCAN to begin capturing views.",
                                        )
                                        .small()
                                        .color(p.success),
                                    );
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Camera disconnected.")
                                                .small()
                                                .color(p.warning),
                                        );
                                        if ui.small_button("Open Camera Studio").clicked() {
                                            ctx.events.publish(AppEvent::NavigateToModule(
                                                module_ids::CAMERA_STUDIO.to_string(),
                                            ));
                                        }
                                    });
                                }
                            });
                        });
                    }
                    ScanSessionStatus::Starting => {
                        loading_state(ui, "Creating scan session directory...", None);
                    }
                    ScanSessionStatus::Active => {
                        let frame_count = ctx.subsystems.scanning.frames.len();
                        let target = ctx.subsystems.scanning.target_frames.max(1);
                        let scan_id = ctx
                            .subsystems
                            .scanning
                            .active_scan_id
                            .clone()
                            .unwrap_or_else(|| "scan".to_string());

                        let auto_turntable =
                            ctx.subsystems.scanning.selected_mode == ScanMode::AutomatedTurntable;
                        let is_turntable_running =
                            ctx.subsystems.scanning.is_automated_turntable_running();

                        ui.horizontal_wrapped(|ui| {
                            if auto_turntable {
                                if is_turntable_running {
                                    if ui.button("Pause Automated Scan").clicked() {
                                        ctx.events.publish(AppEvent::PauseAutomatedScanRequested);
                                    }
                                } else if matches!(
                                    ctx.subsystems.scanning.turntable_state,
                                    AutoTurntableState::Paused { .. }
                                ) {
                                    if ui.button("Resume Automated Scan").clicked() {
                                        ctx.events.publish(AppEvent::ResumeAutomatedScanRequested);
                                    }
                                }
                            }

                            let cap_enabled = cam_connected
                                && !ctx.subsystems.scanning.capture_in_flight
                                && !is_turntable_running;
                            let cap_btn = egui::Button::new(
                                RichText::new("Capture Frame (Space)")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(p.accent)
                            .min_size(Vec2::new(175.0, 34.0));
                            if ui.add_enabled(cap_enabled, cap_btn).clicked() {
                                ctx.events.publish(AppEvent::CaptureFrameRequested);
                            }

                            let auto_running = ctx.subsystems.scanning.auto_capture_running;
                            let auto_label = if auto_running {
                                "Auto Capture: ON"
                            } else {
                                "Auto Capture: OFF"
                            };
                            if ui
                                .add_enabled(
                                    cam_connected,
                                    egui::Button::new(auto_label).selected(auto_running),
                                )
                                .on_hover_text(
                                    "Automatically capture frames on the configured interval (pauses if locked target leaves frame)",
                                )
                                .clicked()
                            {
                                ctx.subsystems.scanning.auto_capture_running = !auto_running;
                                if !auto_running {
                                    ctx.subsystems.scanning.next_auto_capture_at = Some(
                                        Instant::now()
                                            + Duration::from_secs_f32(
                                                ctx.subsystems
                                                    .scanning
                                                    .interval_seconds
                                                    .max(0.5),
                                            ),
                                    );
                                } else {
                                    ctx.subsystems.scanning.next_auto_capture_at = None;
                                }
                            }

                            if ui
                                .add_enabled(
                                    frame_count > 0,
                                    egui::Button::new("Finish & Save Dataset"),
                                )
                                .on_disabled_hover_text("Capture at least one frame first.")
                                .clicked()
                            {
                                ctx.events.publish(AppEvent::FinishScanSessionRequested);
                            }

                            if ui.button("Cancel Session").clicked() {
                                ctx.state.confirm_dialog = Some(ConfirmDialogState {
                                    title: "Cancel Active Scan Session?".to_string(),
                                    message: format!(
                                        "Stop session '{scan_id}'? Any images already captured will remain preserved on disk."
                                    ),
                                    confirm_label: "Cancel Session".to_string(),
                                    action: ConfirmAction::CancelScanSession,
                                });
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    status_badge(
                                        ui,
                                        &format!("{scan_id}: {frame_count}/{target} frames"),
                                        BadgeTone::Accent,
                                    );
                                },
                            );
                        });

                        ui.add_space(6.0);
                        let progress = (frame_count as f32 / target as f32).min(1.0);
                        ui.add(egui::ProgressBar::new(progress).desired_height(6.0));

                        match &ctx.subsystems.scanning.turntable_state {
                            AutoTurntableState::WaitingMotorMove {
                                step_index,
                                target_angle_deg,
                            } => {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Automated Scan: Rotating turntable to {:.0}° (position {}/{}) — waiting for YOLO UNO DONE...",
                                        target_angle_deg,
                                        step_index + 1,
                                        target
                                    ))
                                    .small()
                                    .color(p.accent),
                                );
                            }
                            AutoTurntableState::Settling {
                                step_index,
                                target_angle_deg,
                                capture_at,
                            } => {
                                let rem_ms = capture_at
                                    .saturating_duration_since(Instant::now())
                                    .as_millis();
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Automated Scan: Settling at {:.0}° (position {}/{}) — capturing sharpest burst in {} ms...",
                                        target_angle_deg,
                                        step_index + 1,
                                        target,
                                        rem_ms
                                    ))
                                    .small()
                                    .color(p.accent),
                                );
                            }
                            AutoTurntableState::Capturing {
                                step_index,
                                target_angle_deg,
                            } => {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Automated Scan: Capturing burst & segmenting mask at {:.0}° ({}/{})...",
                                        target_angle_deg,
                                        step_index + 1,
                                        target
                                    ))
                                    .small()
                                    .color(p.success),
                                );
                            }
                            AutoTurntableState::Paused { step_index, reason } => {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Automated Scan paused at position {}/{}: {}",
                                        step_index + 1,
                                        target,
                                        reason
                                    ))
                                    .small()
                                    .color(p.warning),
                                );
                            }
                            AutoTurntableState::Idle => {}
                        }

                        if ctx.subsystems.scanning.auto_capture_running {
                            let target_lost = ctx.subsystems.camera.target_lock.enabled
                                && ctx.subsystems.camera.target_lock.locked
                                && ctx.subsystems.camera.target_lock.status == "lost";
                            if target_lost {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Auto Capture paused: locked target left frame (re-center or click another object)",
                                    )
                                    .small()
                                    .color(p.warning),
                                );
                            } else if let Some(next_at) =
                                ctx.subsystems.scanning.next_auto_capture_at
                            {
                                let rem = next_at
                                    .saturating_duration_since(Instant::now())
                                    .as_secs_f32();
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Auto-capture active: next shot in {rem:.1}s (rotate object steadily)"
                                    ))
                                    .small()
                                    .color(p.accent),
                                );
                            }
                        }
                    }
                    ScanSessionStatus::Completed {
                        scan_id,
                        session_dir,
                        frame_count,
                        good_frame_count,
                        ready_for_reconstruction,
                    } => {
                        ui.horizontal_wrapped(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Dataset Saved: {scan_id}"))
                                            .size(15.0)
                                            .strong()
                                            .color(p.success),
                                    );
                                    status_badge(
                                        ui,
                                        if ready_for_reconstruction {
                                            "Ready for Milestone 4 Reconstruction"
                                        } else {
                                            "Low Frame Count (<8)"
                                        },
                                        if ready_for_reconstruction {
                                            BadgeTone::Success
                                        } else {
                                            BadgeTone::Warning
                                        },
                                    );
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "{frame_count} frames saved ({good_frame_count} good quality) in {session_dir}"
                                    ))
                                    .small()
                                    .color(p.text_secondary),
                                );
                                if let Some(val) = &ctx.subsystems.scanning.validation_report {
                                    let val_color = if val.ready_for_reconstruction {
                                        p.success
                                    } else {
                                        p.warning
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "Validation: {}/{} positions | {} valid masks | {} missing | {} blurry",
                                            val.captured_count,
                                            val.expected_count,
                                            val.valid_mask_count,
                                            val.missing_angles.len(),
                                            val.blurry_angles.len()
                                        ))
                                        .small()
                                        .color(val_color),
                                    );
                                }
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Start Another Scan").clicked() {
                                        ctx.subsystems.scanning.reset_to_idle();
                                        self.thumbnails.clear();
                                    }
                                    let recon_btn = egui::Button::new(
                                        RichText::new("Reconstruct 3D Model")
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(p.accent);
                                    if ui
                                        .add_enabled(
                                            frame_count >= 3
                                                && !ctx.subsystems.reconstruction.is_running(),
                                            recon_btn,
                                        )
                                        .on_disabled_hover_text(
                                            "At least 3 images are required for 3D reconstruction.",
                                        )
                                        .clicked()
                                    {
                                        ctx.subsystems.reconstruction.selected_scan_id =
                                            Some(scan_id.clone());
                                        ctx.events.publish(
                                            AppEvent::StartReconstructionRequested {
                                                scan_dir: session_dir.clone(),
                                            },
                                        );
                                        ctx.events.publish(AppEvent::NavigateToModule(
                                            module_ids::VIEWER_3D.to_string(),
                                        ));
                                    }
                                },
                            );
                        });
                    }
                }
            });

        if let Some(err) = &ctx.subsystems.scanning.last_error {
            ui.add_space(8.0);
            error_state(ui, "Scanner Error", err);
        }

        ui.add_space(10.0);
        render_turntable_controls(ui, ctx, "scanner_turntable");

        ui.add_space(12.0);

        // Split view: Live preview + guidance (left) and Capture Gallery (right)
        ui.columns(2, |cols| {
            // Left column: Live preview + dynamic rotation guidance
            egui::Frame::new()
                .fill(p.bg_main)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(&mut cols[0], |ui| {
                    ui.label(RichText::new("Live Camera Viewfinder").strong());
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let poly_on = ctx.subsystems.camera.polyhedron.enabled;
                        let expected_faces =
                            ctx.subsystems.camera.polyhedron.expected_lateral_faces;
                        let poly_lbl = if poly_on {
                            format!(
                                "Polyhedron 360°: ON ({}/{})",
                                ctx.subsystems.camera.polyhedron.seen_face_count,
                                expected_faces
                            )
                        } else {
                            "Polyhedron 360°: OFF".to_string()
                        };
                        if ui
                            .selectable_label(poly_on, poly_lbl)
                            .on_hover_text(
                                "Enable blur-resilient multicolored polyhedron lateral-face detection & 360° horizontal rotation tracking",
                            )
                            .clicked()
                        {
                            ctx.events.publish(AppEvent::SetPolyhedronRecognitionRequested {
                                enabled: !poly_on,
                                expected_lateral_faces: Some(expected_faces),
                            });
                        }

                        let lock_on = ctx.subsystems.camera.target_lock.enabled;
                        let lock_lbl = if lock_on {
                            "Target Lock: ON"
                        } else {
                            "Target Lock: OFF"
                        };
                        if ui
                            .selectable_label(lock_on, lock_lbl)
                            .on_hover_text(
                                "Click or drag on the video to lock onto a target object (outline-only green box)",
                            )
                            .clicked()
                        {
                            ctx.subsystems.camera.target_lock.enabled = !lock_on;
                        }

                        if ctx.subsystems.camera.target_lock.locked
                            && ui.small_button("Unlock").clicked()
                        {
                            ctx.events.publish(AppEvent::ClearTargetRequested);
                        } else if ctx.subsystems.camera.polyhedron.enabled
                            && ctx.subsystems.camera.polyhedron.detected
                        {
                            if let Some([x, y, w, h]) = ctx.subsystems.camera.polyhedron.bbox {
                                if ui
                                    .small_button("Auto-Lock")
                                    .on_hover_text(
                                        "Lock outline-only green box onto detected multicolored polyhedron",
                                    )
                                    .clicked()
                                {
                                    ctx.events.publish(AppEvent::LockTargetBoxRequested {
                                        x,
                                        y,
                                        w,
                                        h,
                                    });
                                }
                            }
                        }

                        if ui
                            .add_enabled(cam_connected, egui::Button::new("Zoom / Expand"))
                            .on_hover_text("Open large zoomed preview window")
                            .clicked()
                        {
                            ctx.subsystems.camera.expanded_preview_open = true;
                        }
                    });
                    ui.add_space(4.0);
                    if cam_connected && ctx.subsystems.camera.target_lock.enabled {
                        ui.label(
                            RichText::new(
                                "Click an object to lock (green box), drag a custom box, or click another object to re-select.",
                            )
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                    ui.add_space(6.0);

                    let avail_w = ui.available_width().max(240.0);
                    let preview_h = 280.0;
                    ui.allocate_ui(Vec2::new(avail_w, preview_h), |ui| {
                        if let Some(tex) = &self.live_texture {
                            let tex_size = tex.size_vec2();
                            let scale =
                                (avail_w / tex_size.x).min(preview_h / tex_size.y).min(1.0);
                            let draw_size = tex_size * scale;
                            ui.centered_and_justified(|ui| {
                                render_interactive_camera_image(
                                    ui,
                                    tex,
                                    draw_size,
                                    &ctx.subsystems.camera.target_lock,
                                    &ctx.subsystems.camera.polyhedron,
                                    &mut self.drag_start,
                                    ctx.events,
                                );
                            });
                        } else {
                            ui.centered_and_justified(|ui| {
                                empty_state(
                                    ui,
                                    "camera",
                                    "Camera Preview Offline",
                                    "Start your camera in Camera Studio to see the live viewfinder here.",
                                );
                            });
                        }
                    });

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    if ctx.subsystems.camera.polyhedron.enabled {
                        let poly = &ctx.subsystems.camera.polyhedron;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("360° Horizontal Rotation Cycle")
                                    .strong()
                                    .color(p.accent),
                            );
                            let cycle_tone = if poly.cycle_completed {
                                BadgeTone::Success
                            } else {
                                BadgeTone::Accent
                            };
                            status_badge(
                                ui,
                                &format!(
                                    "{:.0}° / 360°  |  {}/{} lateral faces",
                                    poly.estimated_angle_deg,
                                    poly.seen_face_count,
                                    poly.expected_lateral_faces
                                ),
                                cycle_tone,
                            );
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::ProgressBar::new(poly.cycle_progress.clamp(0.0, 1.0))
                                .desired_height(7.0),
                        );

                        if !poly.seen_faces.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for sf in &poly.seen_faces {
                                    let swatch =
                                        egui::Color32::from_rgb(sf.rgb[0], sf.rgb[1], sf.rgb[2]);
                                    let mark = if sf.captured_views > 0 { "✓" } else { "○" };
                                    let border_col = if sf.currently_visible {
                                        swatch
                                    } else {
                                        p.border
                                    };
                                    egui::Frame::new()
                                        .fill(p.bg_sidebar)
                                        .stroke(Stroke::new(
                                            if sf.currently_visible { 1.5_f32 } else { 1.0_f32 },
                                            border_col,
                                        ))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.colored_label(swatch, "■");
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} {} ({})",
                                                        sf.color_name, mark, sf.captured_views
                                                    ))
                                                    .small()
                                                    .color(p.text_primary),
                                                );
                                            });
                                        });
                                }
                            });
                        }

                        ui.add_space(4.0);
                        let hint_text = if poly.rotation_hint.is_empty() {
                            "Rotate the polyhedron horizontally around its vertical axis (360°). Top and bottom faces do not need to be scanned."
                        } else {
                            poly.rotation_hint.as_str()
                        };
                        ui.label(
                            RichText::new(hint_text)
                                .small()
                                .color(if poly.cycle_completed {
                                    p.success
                                } else {
                                    p.text_secondary
                                }),
                        );
                    } else {
                        let (step_title, step_body) =
                            Self::guidance_step(ctx.subsystems.scanning.frames.len());
                        ui.label(RichText::new(step_title).strong().color(p.accent));
                        ui.label(RichText::new(step_body).small().color(p.text_secondary));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Multi-view photogrammetry requires overlapping viewpoints; single-frame captures cannot reconstruct a complete 3D mesh.",
                            )
                            .small()
                            .color(p.warning),
                        );
                    }
                });

            // Right column: Capture Gallery
            egui::Frame::new()
                .fill(p.bg_main)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(&mut cols[1], |ui| {
                    let frames = ctx.subsystems.scanning.frames.clone();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Capture Gallery ({})", frames.len())).strong(),
                        );
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let warns = ctx.subsystems.scanning.warning_frame_count();
                                if warns > 0 {
                                    status_badge(
                                        ui,
                                        &format!("{warns} quality warning(s)"),
                                        BadgeTone::Warning,
                                    );
                                }
                            },
                        );
                    });
                    ui.add_space(6.0);

                    if frames.is_empty() {
                        empty_state(
                            ui,
                            "camera",
                            "No Captured Frames",
                            "Click START SCAN and capture images from multiple angles around the object.",
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(360.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for frame in frames.iter().rev() {
                                    egui::Frame::new()
                                        .fill(p.bg_sidebar)
                                        .stroke(Stroke::new(1.0_f32, p.border))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                if let Some(tex_id) = self.ensure_thumbnail(
                                                    ui.ctx(),
                                                    &frame.frame_id,
                                                    &frame.thumbnail_path,
                                                ) {
                                                    ui.image((tex_id, Vec2::new(88.0, 56.0)));
                                                }
                                                ui.vertical(|ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(&frame.filename)
                                                                .monospace()
                                                                .strong(),
                                                        );
                                                        if let Some(ang) = frame.commanded_angle_deg {
                                                            status_badge(
                                                                ui,
                                                                &format!("{ang:.0}°"),
                                                                BadgeTone::Accent,
                                                            );
                                                        }
                                                        if let Some(seg) = &frame.segmentation_status {
                                                            let seg_tone = if seg == "valid" {
                                                                BadgeTone::Success
                                                            } else if seg == "invalid" {
                                                                BadgeTone::Error
                                                            } else {
                                                                BadgeTone::Neutral
                                                            };
                                                            status_badge(
                                                                ui,
                                                                &format!("Mask: {seg}"),
                                                                seg_tone,
                                                            );
                                                        }
                                                        let (grade_lbl, grade_tone) =
                                                            match frame.quality_grade.as_str() {
                                                                "good" => {
                                                                    ("Good", BadgeTone::Success)
                                                                }
                                                                "warning" => {
                                                                    ("Warning", BadgeTone::Warning)
                                                                }
                                                                _ => ("Low Quality", BadgeTone::Error),
                                                            };
                                                        status_badge(ui, grade_lbl, grade_tone);
                                                    });
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Sharpness: {:.1} | Exposure: {} ({:.0}/255)",
                                                            frame.blur_score,
                                                            frame.exposure_status,
                                                            frame.mean_brightness
                                                        ))
                                                        .small()
                                                        .color(p.text_secondary),
                                                    );
                                                    for w in &frame.warnings {
                                                        ui.label(
                                                            RichText::new(format!("! {w}"))
                                                                .small()
                                                                .color(p.warning),
                                                        );
                                                    }
                                                });

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui
                                                            .small_button("Delete")
                                                            .on_hover_text(
                                                                "Remove this frame from the scan dataset",
                                                            )
                                                            .clicked()
                                                        {
                                                            ctx.events.publish(
                                                                AppEvent::DeleteCapturedFrameRequested {
                                                                    frame_id: frame.frame_id.clone(),
                                                                },
                                                            );
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            });
                    }
                });
        });

        render_expanded_camera_modal(
            ui.ctx(),
            self.live_texture.as_ref(),
            &mut self.drag_start,
            ctx,
        );
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        let session_active = ctx.subsystems.scanning.is_active();

        ui.label(RichText::new("Scanning Mode").strong());
        ui.add_space(6.0);
        for mode in ScanMode::ALL {
            let enabled = !mode.is_planned_only() && !session_active;
            ui.add_enabled_ui(enabled, |ui| {
                ui.radio_value(
                    &mut ctx.subsystems.scanning.selected_mode,
                    mode,
                    mode.label(),
                );
            });
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Capture Settings").strong());
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.label("Target Frames:");
            ui.add(egui::DragValue::new(&mut ctx.subsystems.scanning.target_frames).range(8..=72));
        });

        ui.horizontal(|ui| {
            ui.label("Auto Interval (s):");
            ui.add(
                egui::DragValue::new(&mut ctx.subsystems.scanning.interval_seconds)
                    .speed(0.2)
                    .range(0.5..=30.0),
            );
        });

        ui.horizontal(|ui| {
            ui.label("Blur Threshold:");
            ui.add(
                egui::DragValue::new(&mut ctx.subsystems.scanning.blur_threshold)
                    .speed(2.0)
                    .range(10.0..=300.0),
            );
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        ui.label(RichText::new("Automated 360° Turntable").strong());
        ui.add_space(4.0);
        ui.add_enabled_ui(!session_active, |ui| {
            ui.horizontal(|ui| {
                ui.label("Rotation Range (°):");
                ui.add(
                    egui::DragValue::new(&mut ctx.subsystems.scanning.rotation_range_deg)
                        .speed(5.0)
                        .range(30.0..=360.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Angle Step (°):");
                ui.add(
                    egui::DragValue::new(&mut ctx.subsystems.scanning.angle_step_deg)
                        .speed(1.0)
                        .range(2.0..=90.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Burst Frames / Pos:");
                ui.add(
                    egui::DragValue::new(&mut ctx.subsystems.scanning.capture_burst_frames)
                        .range(1..=15),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Settle Time (ms):");
                ui.add(
                    egui::DragValue::new(&mut ctx.subsystems.scanning.settle_time_ms)
                        .speed(50.0)
                        .range(0..=5000),
                );
            });
            ui.checkbox(
                &mut ctx.subsystems.scanning.auto_segmentation,
                "Auto Silhouette Segmentation",
            );
        });
        let planned_count = ctx.subsystems.scanning.planned_angles().len();
        ui.label(
            RichText::new(format!(
                "Planned positions: {planned_count} (0°..{:.0}° in {:.0}° steps, side views only)",
                (planned_count.saturating_sub(1) as f32) * ctx.subsystems.scanning.angle_step_deg,
                ctx.subsystems.scanning.angle_step_deg
            ))
            .small()
            .color(p.text_secondary),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let cam_ok = ctx.state.camera_status.is_connected();
            if ui
                .add_enabled(cam_ok, egui::Button::new("Capture Empty Background"))
                .on_hover_text(
                    "Capture an image of the empty turntable before placing your object for sharpest silhouette masks.",
                )
                .clicked()
            {
                ctx.events
                    .publish(AppEvent::CaptureBackgroundReferenceRequested);
            }
            if ctx.subsystems.scanning.has_background_reference
                && ui.small_button("Clear BG").clicked()
            {
                ctx.events
                    .publish(AppEvent::ClearBackgroundReferenceRequested);
            }
        });
        if ctx.subsystems.scanning.has_background_reference {
            status_badge(ui, "Background Ref Active", BadgeTone::Success);
        }
        if let Some(dir) = ctx.subsystems.scanning.active_session_dir.clone() {
            ui.add_space(4.0);
            if ui.small_button("Validate Current Dataset").clicked() {
                ctx.events.publish(AppEvent::ValidateScanDatasetRequested {
                    scan_dir: dir.display().to_string(),
                });
            }
        }
        if let Some(val) = ctx.subsystems.scanning.validation_report.clone() {
            if !val.missing_angles.is_empty() && session_active {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Retake Missing Angles:")
                        .small()
                        .strong()
                        .color(p.warning),
                );
                ui.horizontal_wrapped(|ui| {
                    for &ang in val.missing_angles.iter().take(6) {
                        if ui.small_button(format!("Retake {ang:.0}°")).clicked() {
                            ctx.events.publish(AppEvent::RetakeAngleRequested {
                                angle_deg: ang as f32,
                            });
                        }
                    }
                });
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Session Summary").strong());
        ui.label(
            RichText::new(format!(
                "Session: {}",
                ctx.subsystems
                    .scanning
                    .active_scan_id
                    .as_deref()
                    .unwrap_or("None")
            ))
            .small()
            .color(p.text_primary),
        );
        ui.label(
            RichText::new(format!(
                "Captured: {} ({} good, {} warnings)",
                ctx.subsystems.scanning.frames.len(),
                ctx.subsystems.scanning.good_frame_count(),
                ctx.subsystems.scanning.warning_frame_count()
            ))
            .small()
            .color(p.text_secondary),
        );
        if let Some(dir) = &ctx.subsystems.scanning.active_session_dir {
            ui.label(
                RichText::new(format!("Dir: {}", dir.display()))
                    .monospace()
                    .small()
                    .color(p.text_secondary),
            );
        }

        if ctx.subsystems.camera.polyhedron.enabled {
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Horizontal 360° Polyhedron").strong());
            ui.add_space(4.0);
            let mut expected = ctx.subsystems.camera.polyhedron.expected_lateral_faces;
            ui.horizontal(|ui| {
                ui.label("Lateral Faces:");
                if ui
                    .add(egui::DragValue::new(&mut expected).range(3..=12))
                    .on_hover_text(
                        "Number of lateral side faces around the vertical axis (e.g. 4 for a cube; top/bottom excluded)",
                    )
                    .changed()
                {
                    ctx.events.publish(AppEvent::SetPolyhedronRecognitionRequested {
                        enabled: true,
                        expected_lateral_faces: Some(expected),
                    });
                }
            });
            ui.label(
                RichText::new(format!(
                    "Rotation: {:.0}° / 360° ({}/{} lateral faces)",
                    ctx.subsystems.camera.polyhedron.estimated_angle_deg,
                    ctx.subsystems.camera.polyhedron.seen_face_count,
                    ctx.subsystems.camera.polyhedron.expected_lateral_faces
                ))
                .small()
                .color(if ctx.subsystems.camera.polyhedron.cycle_completed {
                    p.success
                } else {
                    p.text_secondary
                }),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Visible Lateral Faces ({})",
                    ctx.subsystems.camera.polyhedron.face_count
                ))
                .small()
                .strong(),
            );
            if ctx.subsystems.camera.polyhedron.faces.is_empty() {
                ui.label(
                    RichText::new("No colored faces segmented in current view.")
                        .small()
                        .color(p.text_secondary),
                );
            } else {
                for face in &ctx.subsystems.camera.polyhedron.faces {
                    let swatch = egui::Color32::from_rgb(face.rgb[0], face.rgb[1], face.rgb[2]);
                    ui.horizontal(|ui| {
                        ui.colored_label(swatch, "■");
                        ui.label(
                            RichText::new(format!(
                                "F{}: {} ({:.0}%)",
                                face.face_index + 1,
                                face.color_name,
                                face.confidence * 100.0
                            ))
                            .small()
                            .color(p.text_primary),
                        );
                    });
                }
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Photogrammetry Pipeline").strong());
        ui.add_space(4.0);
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
        ui.add_space(6.0);
        for stage in ReconstructionStage::ALL {
            ui.label(RichText::new(stage.label()).small().color(p.text_secondary));
        }
        ui.add_space(6.0);
        status_badge(ui, "COLMAP + Open3D (Milestone 4)", BadgeTone::Neutral);
    }
}
