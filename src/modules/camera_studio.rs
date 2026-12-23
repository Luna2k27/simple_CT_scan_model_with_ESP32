use egui::{CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::core::app_state::{CameraConnectionStatus, PythonEngineStatus};
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::ui::components::camera_view::{
    render_expanded_camera_modal, render_interactive_camera_image,
};
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::error_state::error_state;
use crate::ui::components::loading_state::loading_state;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

#[derive(Default)]
pub struct CameraStudioModule {
    preview_texture: Option<egui::TextureHandle>,
    drag_start: Option<egui::Pos2>,
    brightness_draft: Option<f64>,
    contrast_draft: Option<f64>,
    exposure_draft: Option<f64>,
    focus_draft: Option<f64>,
    autofocus_draft: Option<bool>,
}

impl CameraStudioModule {
    fn sync_drafts(&mut self, ctx: &ModuleContext<'_>) {
        let controls = &ctx.subsystems.camera.controls;
        self.brightness_draft = controls.brightness.supported.then_some(controls.brightness.value);
        self.contrast_draft = controls.contrast.supported.then_some(controls.contrast.value);
        self.exposure_draft = controls.exposure.supported.then_some(controls.exposure.value);
        self.focus_draft = controls.focus.supported.then_some(controls.focus.value);
        self.autofocus_draft = controls
            .autofocus
            .supported
            .then_some(controls.autofocus.value > 0.5);
    }
}

impl AppModule for CameraStudioModule {
    fn id(&self) -> &str {
        module_ids::CAMERA_STUDIO
    }

    fn title(&self) -> &str {
        "Camera Studio"
    }

    fn icon(&self) -> &str {
        "camera"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::Primary
    }

    fn description(&self) -> &str {
        "Discover USB/UVC cameras, configure resolution and frame rate, and inspect real-time video preview."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_activate(&mut self, ctx: &mut ModuleContext<'_>) {
        if ctx.subsystems.camera.devices().is_empty()
            && matches!(ctx.state.python_status, PythonEngineStatus::Ready { .. })
        {
            ctx.events.publish(AppEvent::DetectCamerasRequested);
        }
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut ModuleContext<'_>) {
        match event {
            AppEvent::CameraStarted { .. } => {
                self.sync_drafts(ctx);
            }
            AppEvent::CameraStopped | AppEvent::CameraDisconnected(_) => {
                self.preview_texture = None;
                self.brightness_draft = None;
                self.contrast_draft = None;
                self.exposure_draft = None;
                self.focus_draft = None;
                self.autofocus_draft = None;
            }
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);

        // Poll latest frame from non-blocking receiver when connected.
        if ctx.state.camera_status.is_connected() {
            if let Some(frame) = ctx.subsystems.camera.take_latest_frame() {
                let image = egui::ColorImage::from_rgb([frame.width, frame.height], &frame.rgb);
                match &mut self.preview_texture {
                    Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                    None => {
                        self.preview_texture = Some(ui.ctx().load_texture(
                            "camera_studio_preview",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
            }
        } else if self.preview_texture.is_some() {
            self.preview_texture = None;
        }

        let (badge_text, badge_tone) = match &ctx.state.camera_status {
            CameraConnectionStatus::Connected { .. } => ("Live Stream", BadgeTone::Success),
            CameraConnectionStatus::Connecting { .. } => ("Connecting...", BadgeTone::Accent),
            CameraConnectionStatus::Disconnected => ("Disconnected", BadgeTone::Neutral),
            CameraConnectionStatus::Error(_) => ("Error", BadgeTone::Error),
        };

        panel_header(
            ui,
            self.title(),
            self.description(),
            Some((badge_text, badge_tone)),
        );

        let engine_ready = matches!(ctx.state.python_status, PythonEngineStatus::Ready { .. });
        let is_connected = ctx.state.camera_status.is_connected();
        let is_connecting = matches!(ctx.state.camera_status, CameraConnectionStatus::Connecting { .. });

        // Device selection & connection bar
        egui::Frame::new()
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Camera Device:").strong());

                    let selected_label = ctx
                        .subsystems
                        .camera
                        .selected_device()
                        .map(|d| d.name.clone())
                        .unwrap_or_else(|| "No camera detected".to_string());

                    let devices = ctx.subsystems.camera.devices().to_vec();
                    egui::ComboBox::from_id_salt("camera_studio_device")
                        .selected_text(selected_label)
                        .width(300.0)
                        .show_ui(ui, |ui| {
                            if devices.is_empty() {
                                ui.label(
                                    RichText::new("Click 'Detect Cameras' to scan OS devices")
                                        .color(p.text_secondary),
                                );
                            } else {
                                for dev in &devices {
                                    ui.selectable_value(
                                        &mut ctx.subsystems.camera.selected_device_id,
                                        Some(dev.device_id.clone()),
                                        &dev.name,
                                    );
                                }
                            }
                        });

                    if ui
                        .add_enabled(engine_ready && !is_connecting, egui::Button::new("Detect Cameras"))
                        .on_hover_text("Enumerate cameras via OpenCV DirectShow and Media Foundation")
                        .clicked()
                    {
                        ctx.events.publish(AppEvent::DetectCamerasRequested);
                    }

                    let can_start = engine_ready
                        && !is_connected
                        && !is_connecting
                        && ctx.subsystems.camera.selected_device_id.is_some();

                    if ui
                        .add_enabled(can_start, egui::Button::new("Start Camera"))
                        .clicked()
                    {
                        if let Some(device_id) = ctx.subsystems.camera.selected_device_id.clone() {
                            let (w, h) = ctx.subsystems.camera.settings.resolution;
                            let fps = ctx.subsystems.camera.settings.fps;
                            ctx.events.publish(AppEvent::StartCameraRequested {
                                device_id,
                                width: w,
                                height: h,
                                fps,
                            });
                        }
                    }

                    if ui
                        .add_enabled(is_connected || is_connecting, egui::Button::new("Stop Camera"))
                        .clicked()
                    {
                        ctx.events.publish(AppEvent::StopCameraRequested);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        status_badge(
                            ui,
                            &format!("{} detected", devices.len()),
                            BadgeTone::Neutral,
                        );
                    });
                });
            });

        if let Some(err) = &ctx.subsystems.camera.last_error {
            ui.add_space(10.0);
            error_state(ui, "Camera Error", err);
        }

        ui.add_space(12.0);

        // Live preview viewport container
        egui::Frame::new()
            .fill(p.bg_main)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(0))
            .show(ui, |ui| {
                // Viewport header bar
                egui::Frame::new()
                    .fill(p.bg_sidebar)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some((w, h)) = ctx.subsystems.camera.actual_resolution {
                                let target_fps = ctx.subsystems.camera.actual_fps.unwrap_or(0);
                                let measured = ctx.subsystems.camera.measured_fps;
                                let dev_name = ctx
                                    .subsystems
                                    .camera
                                    .active_device_name
                                    .as_deref()
                                    .unwrap_or("Camera");
                                ui.label(
                                    RichText::new(format!(
                                        "{dev_name}  |  {w}x{h}  |  Measured: {measured:.1} FPS (target {target_fps})"
                                    ))
                                    .small()
                                    .color(p.text_primary),
                                );
                            } else {
                                let (w, h) = ctx.subsystems.camera.settings.resolution;
                                let fps = ctx.subsystems.camera.settings.fps;
                                ui.label(
                                    RichText::new(format!("Target Stream: {w}x{h} @ {fps} FPS"))
                                        .small()
                                        .color(p.text_secondary),
                                );
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(is_connected, egui::Button::new("Zoom / Expand"))
                                    .on_hover_text("Open large zoomed camera view")
                                    .clicked()
                                {
                                    ctx.subsystems.camera.expanded_preview_open = true;
                                }

                                if ctx.subsystems.camera.target_lock.locked
                                    && ui.small_button("Unlock Target").clicked()
                                {
                                    ctx.events.publish(AppEvent::ClearTargetRequested);
                                }

                                let lock_on = ctx.subsystems.camera.target_lock.enabled;
                                let lock_lbl = if lock_on {
                                    "Target Lock: ON"
                                } else {
                                    "Target Lock: OFF"
                                };
                                if ui.selectable_label(lock_on, lock_lbl).clicked() {
                                    ctx.subsystems.camera.target_lock.enabled = !lock_on;
                                }

                                let poly_on = ctx.subsystems.camera.polyhedron.enabled;
                                let expected_faces =
                                    ctx.subsystems.camera.polyhedron.expected_lateral_faces;
                                let poly_lbl = if poly_on {
                                    format!(
                                        "Polyhedron: ON ({}/{})",
                                        ctx.subsystems.camera.polyhedron.seen_face_count,
                                        expected_faces
                                    )
                                } else {
                                    "Polyhedron: OFF".to_string()
                                };
                                if ui.selectable_label(poly_on, poly_lbl).clicked() {
                                    ctx.events.publish(
                                        AppEvent::SetPolyhedronRecognitionRequested {
                                            enabled: !poly_on,
                                            expected_lateral_faces: Some(expected_faces),
                                        },
                                    );
                                }
                            });
                        });
                    });

                ui.separator();

                let avail = ui.available_size();
                let view_w = avail.x.max(320.0);
                let view_h = avail.y.max(380.0);

                ui.allocate_ui(Vec2::new(view_w, view_h), |ui| {
                    if let Some(tex) = &self.preview_texture {
                        let tex_size = tex.size_vec2();
                        let scale = (view_w / tex_size.x).min(view_h / tex_size.y).min(1.0);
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
                    } else if is_connecting {
                        ui.centered_and_justified(|ui| {
                            loading_state(ui, "Connecting to camera device...", None);
                        });
                    } else if is_connected {
                        ui.centered_and_justified(|ui| {
                            loading_state(ui, "Waiting for first video frame...", None);
                        });
                    } else {
                        let empty_title = if ctx.subsystems.camera.devices().is_empty() {
                            "No Cameras Detected"
                        } else {
                            "Camera Preview Stopped"
                        };
                        let empty_sub = if ctx.subsystems.camera.devices().is_empty() {
                            "Connect a USB webcam or capture device and click 'Detect Cameras'."
                        } else {
                            "Select a detected camera above and click 'Start Camera' to stream live video."
                        };
                        ui.centered_and_justified(|ui| {
                            empty_state(ui, "camera", empty_title, empty_sub);
                        });
                    }
                });
            });

        render_expanded_camera_modal(
            ui.ctx(),
            self.preview_texture.as_ref(),
            &mut self.drag_start,
            ctx,
        );
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        let is_connected = ctx.state.camera_status.is_connected();

        ui.label(RichText::new("Stream Settings").strong());
        ui.add_space(6.0);

        let current_res = ctx.subsystems.camera.settings.resolution;
        egui::ComboBox::from_label("Resolution")
            .selected_text(format!("{}x{}", current_res.0, current_res.1))
            .show_ui(ui, |ui| {
                for res in [(320, 240), (640, 480), (1280, 720), (1920, 1080)] {
                    ui.selectable_value(
                        &mut ctx.subsystems.camera.settings.resolution,
                        res,
                        format!("{}x{}", res.0, res.1),
                    );
                }
            });

        ui.add_space(6.0);
        egui::ComboBox::from_label("Frame Rate")
            .selected_text(format!("{} FPS", ctx.subsystems.camera.settings.fps))
            .show_ui(ui, |ui| {
                for fps in [15, 30, 60] {
                    ui.selectable_value(
                        &mut ctx.subsystems.camera.settings.fps,
                        fps,
                        format!("{fps} FPS"),
                    );
                }
            });

        if is_connected {
            ui.add_space(8.0);
            if ui.button("Apply Resolution / FPS").clicked() {
                if let Some(device_id) = ctx.subsystems.camera.selected_device_id.clone() {
                    let (w, h) = ctx.subsystems.camera.settings.resolution;
                    let fps = ctx.subsystems.camera.settings.fps;
                    ctx.events.publish(AppEvent::StartCameraRequested {
                        device_id,
                        width: w,
                        height: h,
                        fps,
                    });
                }
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Sensor Controls").strong());
        ui.add_space(6.0);

        if !is_connected {
            ui.label(
                RichText::new(
                    "Connect a camera to query backend-supported brightness, contrast, and exposure controls.",
                )
                .small()
                .color(p.text_secondary),
            );
            return;
        }

        let controls = ctx.subsystems.camera.controls.clone();
        let mut any_supported = false;

        if controls.brightness.supported {
            any_supported = true;
            let val = self.brightness_draft.get_or_insert(controls.brightness.value);
            ui.horizontal(|ui| {
                ui.label("Brightness:");
                ui.add(egui::DragValue::new(val).speed(1.0));
            });
        } else {
            ui.label(
                RichText::new("Brightness: Not supported by backend")
                    .small()
                    .color(p.text_secondary),
            );
        }

        if controls.contrast.supported {
            any_supported = true;
            let val = self.contrast_draft.get_or_insert(controls.contrast.value);
            ui.horizontal(|ui| {
                ui.label("Contrast:");
                ui.add(egui::DragValue::new(val).speed(1.0));
            });
        } else {
            ui.label(
                RichText::new("Contrast: Not supported by backend")
                    .small()
                    .color(p.text_secondary),
            );
        }

        if controls.exposure.supported {
            any_supported = true;
            let val = self.exposure_draft.get_or_insert(controls.exposure.value);
            ui.horizontal(|ui| {
                ui.label("Exposure:");
                ui.add(egui::DragValue::new(val).speed(0.5));
            });
        } else {
            ui.label(
                RichText::new("Exposure: Not supported by backend")
                    .small()
                    .color(p.text_secondary),
            );
        }

        if controls.autofocus.supported {
            any_supported = true;
            let val = self
                .autofocus_draft
                .get_or_insert(controls.autofocus.value > 0.5);
            ui.checkbox(val, "Autofocus");
        }

        if controls.focus.supported {
            any_supported = true;
            let val = self.focus_draft.get_or_insert(controls.focus.value);
            ui.horizontal(|ui| {
                ui.label("Focus:");
                ui.add(egui::DragValue::new(val).speed(1.0));
            });
        } else {
            ui.label(
                RichText::new("Focus: Not supported by backend")
                    .small()
                    .color(p.text_secondary),
            );
        }

        if any_supported {
            ui.add_space(8.0);
            if ui.button("Apply Sensor Controls").clicked() {
                ctx.events.publish(AppEvent::UpdateCameraControlsRequested {
                    brightness: self.brightness_draft,
                    contrast: self.contrast_draft,
                    exposure: self.exposure_draft,
                    focus: self.focus_draft,
                    autofocus: self.autofocus_draft.map(|b| if b { 1.0 } else { 0.0 }),
                });
            }
        }
    }
}
