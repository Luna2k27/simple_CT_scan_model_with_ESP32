use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::core::app_state::{
    AppState, CameraConnectionStatus, ConfirmAction, OperationProgress,
};
use crate::core::config::AppConfig;
use crate::core::error::AppError;
use crate::core::events::{AppEvent, EventBus, NotificationLevel};
use crate::core::module_interface::ModuleContext;
use crate::core::module_registry::ModuleRegistry;
use crate::core::navigation::{module_ids, NavItem};
use crate::core::task_manager::TaskManager;
use crate::modules::register_builtin_modules;
use crate::subsystems::camera::{
    CameraControls, CameraDeviceInfo, PolyhedronLiveState, TargetLockState,
};
use crate::subsystems::reconstruction::{
    ReconstructionPipeline, ReconstructionReport, ReconstructionRunState,
};
use crate::subsystems::scanning::{
    AutoTurntableState, CapturedFrameInfo, DatasetValidationReport, ScanMode, ScanSessionStatus,
    ScanningSubsystem,
};
use crate::subsystems::vision::{update_python_status, EngineResponse, WorkerOutput};
use crate::subsystems::Subsystems;
use crate::ui;

pub struct ScannerStudioApp {
    state: AppState,
    events: EventBus,
    tasks: TaskManager,
    subsystems: Subsystems,
    registry: ModuleRegistry,
    nav_items: Vec<NavItem>,
}

impl ScannerStudioApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: AppConfig,
        startup_warning: Option<String>,
    ) -> anyhow::Result<Self> {
        let mut state = AppState::from_config(config, startup_warning);
        ui::theme::apply_theme(&cc.egui_ctx, state.theme);

        let mut events = EventBus::new();
        let mut tasks = TaskManager::new()?;
        let mut subsystems = Subsystems::new();
        subsystems.scanning.rotation_range_deg = state.config.scanner.rotation_range;
        subsystems.scanning.angle_step_deg = state.config.scanner.angle_step;
        subsystems.scanning.capture_burst_frames = state.config.scanner.capture_frames.max(1);
        subsystems.scanning.settle_time_ms = state.config.scanner.settle_time_ms;
        subsystems.scanning.auto_segmentation = state.config.scanner.auto_segmentation;
        subsystems.hardware.rev_duration_ms = state.config.scanner.rev_duration_ms;
        subsystems.camera.settings.resolution = (
            state.config.scanner.camera_resolution[0],
            state.config.scanner.camera_resolution[1],
        );
        if state.config.scanner.reconstruction_method == "visual_hull" {
            subsystems.reconstruction.pipeline = ReconstructionPipeline::VisualHull;
        }

        if let Err(err) = subsystems.storage.ensure_directories(&state.config.paths) {
            tracing::warn!(error = %err, "Unable to verify workspace data directories");
            let msg = err.user_message();
            state.push_log("WARN", "Storage", &msg);
            state.banner = Some((NotificationLevel::Warning, msg));
        }

        subsystems
            .reconstruction
            .refresh_saved_scans(std::path::Path::new(&state.config.paths.scans_dir));
        let presets_dir = PathBuf::from(&state.config.paths.models_dir).join("presets");
        subsystems.presets.discover_manifest_presets(&presets_dir);

        let mut registry = ModuleRegistry::new();
        register_builtin_modules(&mut registry)?;

        subsystems.registered_modules = registry.descriptors();
        let nav_items = registry.nav_items();

        if !registry.contains(&state.active_module_id) {
            let missing = state.active_module_id.clone();
            tracing::warn!(module_id = %missing, "Configured default_module is unavailable; falling back to workspace");
            state.banner = Some((
                NotificationLevel::Warning,
                format!("Default module '{missing}' is unavailable; opened Workspace instead."),
            ));
            state.active_module_id = module_ids::WORKSPACE.to_string();
        }

        let active_id = state.active_module_id.clone();
        if let Some(active_module) = registry.get_mut(&active_id) {
            let mut ctx = ModuleContext {
                state: &mut state,
                events: &mut events,
                tasks: &mut tasks,
                subsystems: &mut subsystems,
                render_state: cc.wgpu_render_state.as_ref(),
            };
            active_module.on_activate(&mut ctx);
        }

        // Start persistent Python worker & verify protocol handshake on launch.
        events.publish(AppEvent::PythonEngineStatusRequested);

        Ok(Self {
            state,
            events,
            tasks,
            subsystems,
            registry,
            nav_items,
        })
    }

    fn poll_python_worker(&mut self, egui_ctx: &egui::Context) {
        let outputs = self.subsystems.vision.poll_outputs();
        for output in outputs {
            match output {
                WorkerOutput::Response(resp) => self.handle_worker_response(resp, egui_ctx),
                WorkerOutput::Exited(reason) => {
                    tracing::warn!(reason = %reason, "Python worker exited");
                    if self.state.camera_status.is_connected() {
                        self.subsystems.camera.stop_stream();
                        self.state.camera_status =
                            CameraConnectionStatus::Error("Camera worker stopped".to_string());
                    }
                    self.events.publish(AppEvent::PythonEngineFailed(reason));
                }
            }
        }
    }

    fn handle_worker_response(&mut self, resp: EngineResponse, egui_ctx: &egui::Context) {
        if !resp.ok {
            let code = resp
                .error
                .as_ref()
                .map(|e| e.code.as_str())
                .unwrap_or("WORKER_ERROR");
            let msg = resp
                .error
                .as_ref()
                .map(|e| e.message.clone())
                .unwrap_or_else(|| "Unknown Python engine error".to_string());

            match resp.event.as_str() {
                "camera_disconnected" => {
                    self.subsystems.camera.stop_stream();
                    self.subsystems.camera.last_error = Some(msg.clone());
                    self.subsystems.scanning.auto_capture_running = false;
                    self.subsystems.scanning.next_auto_capture_at = None;
                    self.state.camera_status = CameraConnectionStatus::Error(msg.clone());
                    self.events.publish(AppEvent::CameraDisconnected(msg.clone()));
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Error,
                        message: msg,
                    });
                }
                _ if code == "CAMERA_START_FAILED" || code == "CAMERA_SETTINGS_FAILED" => {
                    self.subsystems.camera.stop_stream();
                    self.subsystems.camera.last_error = Some(msg.clone());
                    self.state.camera_status = CameraConnectionStatus::Error(msg.clone());
                    self.state.push_log("ERROR", "Camera", &msg);
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Error,
                        message: msg,
                    });
                }
                _ if code.starts_with("SCAN_") => {
                    self.subsystems.scanning.capture_in_flight = false;
                    self.subsystems.scanning.auto_capture_running = false;
                    self.subsystems.scanning.next_auto_capture_at = None;
                    if let AutoTurntableState::Capturing { step_index, .. }
                    | AutoTurntableState::WaitingMotorMove { step_index, .. }
                    | AutoTurntableState::Settling { step_index, .. } =
                        self.subsystems.scanning.turntable_state
                    {
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Paused {
                            step_index,
                            reason: msg.clone(),
                        };
                    }
                    if matches!(self.subsystems.scanning.status, ScanSessionStatus::Starting) {
                        self.subsystems.scanning.status = ScanSessionStatus::Idle;
                    }
                    self.subsystems.scanning.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Scanner", &msg);
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Error,
                        message: msg,
                    });
                }
                _ if code == "EXPORT_FAILED" => {
                    self.subsystems.export.in_progress = false;
                    self.subsystems.export.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Export", &msg);
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Error,
                        message: msg,
                    });
                }
                _ if code == "TARGET_LOCK_FAILED" => {
                    self.state.push_log("WARN", "TargetLock", &msg);
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Warning,
                        message: msg,
                    });
                }
                _ if code == "RECONSTRUCTION_FAILED" || code == "RECONSTRUCTION_CANCELLED" => {
                    self.subsystems.reconstruction.state =
                        ReconstructionRunState::Failed(msg.clone());
                    self.state.current_operation = "Idle".to_string();
                    self.state.operation_progress = OperationProgress::Idle;
                    let level = if code == "RECONSTRUCTION_CANCELLED" {
                        NotificationLevel::Warning
                    } else {
                        NotificationLevel::Error
                    };
                    self.state.push_log(
                        if code == "RECONSTRUCTION_CANCELLED" {
                            "WARN"
                        } else {
                            "ERROR"
                        },
                        "Reconstruction",
                        &msg,
                    );
                    self.events.publish(AppEvent::Notification { level, message: msg });
                }
                _ => {
                    self.state.push_log("ERROR", "PythonEngine", &msg);
                    self.events.publish(AppEvent::PythonEngineFailed(msg));
                }
            }
            return;
        }

        match resp.event.as_str() {
            "engine_initialized" => {
                let python_version = resp
                    .payload
                    .get("python_version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let protocol_version = resp.protocol_version;
                self.events.publish(AppEvent::PythonEngineReady {
                    python_version,
                    protocol_version,
                });
                // Automatically enumerate connected cameras once the worker is ready.
                self.events.publish(AppEvent::DetectCamerasRequested);
            }
            "cameras_detected" => {
                let cameras: Vec<CameraDeviceInfo> = resp
                    .payload
                    .get("cameras")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();
                let count = cameras.len();
                self.subsystems.camera.set_devices(cameras.clone());
                self.state
                    .push_log("INFO", "Camera", format!("Detected {count} camera device(s)"));
                self.events.publish(AppEvent::CamerasDetected(cameras));
            }
            "camera_started" => {
                let device_id = resp
                    .payload
                    .get("device_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let host = resp
                    .payload
                    .get("stream_host")
                    .and_then(|v| v.as_str())
                    .unwrap_or("127.0.0.1")
                    .to_string();
                let port = resp
                    .payload
                    .get("stream_port")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u16;
                let width = resp
                    .payload
                    .get("actual_width")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32;
                let height = resp
                    .payload
                    .get("actual_height")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32;
                let fps = resp
                    .payload
                    .get("actual_fps")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(30) as u32;
                let controls: CameraControls = resp
                    .payload
                    .get("controls")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();

                let device_name = self
                    .subsystems
                    .camera
                    .devices()
                    .iter()
                    .find(|d| d.device_id == device_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| device_id.clone());

                // start_stream() resets stream metadata, so it must run before the fields are set.
                self.subsystems
                    .camera
                    .start_stream(&host, port, Some(egui_ctx.clone()));
                self.subsystems.camera.last_error = None;
                self.subsystems.camera.actual_resolution = Some((width, height));
                self.subsystems.camera.actual_fps = Some(fps);
                self.subsystems.camera.active_device_name = Some(device_name.clone());
                self.subsystems.camera.controls = controls;

                self.state.camera_status = CameraConnectionStatus::Connected {
                    device_name: device_name.clone(),
                };
                self.state.push_log(
                    "INFO",
                    "Camera",
                    format!("Streaming '{device_name}' at {width}x{height} @ {fps} FPS"),
                );
                self.events.publish(AppEvent::CameraStarted {
                    device_id,
                    width,
                    height,
                    fps,
                });
            }
            "camera_settings_updated" => {
                if let Some(controls) = resp
                    .payload
                    .get("controls")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                {
                    self.subsystems.camera.controls = controls;
                    self.state
                        .push_log("INFO", "Camera", "Updated live camera sensor controls");
                }
            }
            "camera_stopped" => {
                self.subsystems.camera.stop_stream();
                self.subsystems.scanning.auto_capture_running = false;
                self.subsystems.scanning.next_auto_capture_at = None;
                self.state.camera_status = CameraConnectionStatus::Disconnected;
                self.state.push_log("INFO", "Camera", "Camera stream stopped");
                self.events.publish(AppEvent::CameraStopped);
            }
            "target_locked" | "target_updated" | "target_cleared" => {
                let enabled = self.subsystems.camera.target_lock.enabled;
                let value = serde_json::Value::Object(resp.payload.into_iter().collect());
                if let Ok(mut parsed) = serde_json::from_value::<TargetLockState>(value) {
                    parsed.enabled = enabled;
                    if resp.event == "target_locked" {
                        self.state
                            .push_log("INFO", "TargetLock", "Locked onto target object");
                    } else if resp.event == "target_cleared" {
                        self.state.push_log("INFO", "TargetLock", "Target unlocked");
                    }
                    self.subsystems.camera.target_lock = parsed.clone();
                    self.events.publish(AppEvent::TargetLockUpdated(parsed));
                }
            }
            "polyhedron_detected" => {
                let enabled = self.subsystems.camera.polyhedron.enabled;
                let prev_expected = self.subsystems.camera.polyhedron.expected_lateral_faces;
                let value = serde_json::Value::Object(resp.payload.into_iter().collect());
                if let Ok(mut parsed) = serde_json::from_value::<PolyhedronLiveState>(value) {
                    parsed.enabled = enabled;
                    if parsed.expected_lateral_faces == 0 {
                        parsed.expected_lateral_faces = prev_expected;
                    }
                    self.subsystems.camera.polyhedron = parsed;
                }
            }
            "scan_session_started" => {
                let scan_id = resp
                    .payload
                    .get("scan_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scan_001")
                    .to_string();
                let session_dir = resp
                    .payload
                    .get("session_dir")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                self.subsystems.scanning.status = ScanSessionStatus::Active;
                self.subsystems.scanning.active_scan_id = Some(scan_id.clone());
                self.subsystems.scanning.active_session_dir = Some(PathBuf::from(&session_dir));
                self.subsystems.scanning.frames.clear();
                self.subsystems.scanning.last_error = None;
                self.subsystems.scanning.capture_in_flight = false;
                self.subsystems.scanning.last_capture_at = None;
                self.subsystems.scanning.validation_report = None;
                self.subsystems.camera.polyhedron.reset_detection();
                if self.subsystems.scanning.selected_mode == ScanMode::AutoInterval {
                    self.subsystems.scanning.auto_capture_running = true;
                    self.subsystems.scanning.next_auto_capture_at = Some(
                        Instant::now()
                            + Duration::from_secs_f32(
                                self.subsystems.scanning.interval_seconds.max(0.5),
                            ),
                    );
                } else if self.subsystems.scanning.selected_mode == ScanMode::AutomatedTurntable {
                    let angles = self.subsystems.scanning.planned_angles();
                    self.subsystems.scanning.target_frames = angles.len();
                    self.subsystems.scanning.turntable_schedule = angles.clone();
                    if let Some(&first_angle) = angles.first() {
                        let _ = self.subsystems.hardware.set_running(false);
                        let _ = self.subsystems.hardware.zero_position();
                        let settle = Duration::from_millis(self.subsystems.scanning.settle_time_ms);
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Settling {
                            step_index: 0,
                            target_angle_deg: first_angle,
                            capture_at: Instant::now() + settle,
                        };
                    }
                }
                self.state.push_log(
                    "INFO",
                    "Scanner",
                    format!("Started scan session '{scan_id}' in {session_dir}"),
                );
                self.events.publish(AppEvent::ScanSessionStarted {
                    scan_id,
                    session_dir,
                });
            }
            "background_reference_captured" => {
                self.subsystems.scanning.has_background_reference = true;
                self.state.push_log(
                    "INFO",
                    "Scanner",
                    "Captured empty-turntable background reference for silhouette segmentation",
                );
                self.events.publish(AppEvent::Notification {
                    level: NotificationLevel::Success,
                    message: "Background reference captured. Place your object on the turntable to scan."
                        .to_string(),
                });
            }
            "background_reference_cleared" => {
                self.subsystems.scanning.has_background_reference = false;
                self.state
                    .push_log("INFO", "Scanner", "Cleared background reference");
            }
            "scan_dataset_validated" => {
                let value = serde_json::Value::Object(resp.payload.into_iter().collect());
                if let Ok(report) = serde_json::from_value::<DatasetValidationReport>(value) {
                    let summary = format!(
                        "Dataset validated: {}/{} positions ({} valid masks, {} missing)",
                        report.captured_count,
                        report.expected_count,
                        report.valid_mask_count,
                        report.missing_angles.len()
                    );
                    let lvl = if report.ready_for_reconstruction {
                        "INFO"
                    } else {
                        "WARN"
                    };
                    self.state.push_log(lvl, "Scanner", &summary);
                    self.subsystems.scanning.validation_report = Some(report);
                }
            }
            "model_exported" => {
                self.subsystems.export.in_progress = false;
                self.subsystems.export.last_error = None;
                let path = resp
                    .payload
                    .get("output_path")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let bytes = resp
                    .payload
                    .get("bytes")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                self.subsystems.export.last_exported_path = Some(path.clone());
                self.subsystems.export.last_exported_bytes = Some(bytes);
                let msg = format!("Exported 3D model to {path} ({bytes} bytes)");
                self.state.push_log("INFO", "Export", &msg);
                self.events.publish(AppEvent::Notification {
                    level: NotificationLevel::Success,
                    message: msg,
                });
            }
            "frame_captured" => {
                self.subsystems.scanning.capture_in_flight = false;
                let value = serde_json::Value::Object(resp.payload.into_iter().collect());
                if let Ok(frame) = serde_json::from_value::<CapturedFrameInfo>(value) {
                    let note = if frame.warnings.is_empty() {
                        format!("Captured {} (sharpness {:.1})", frame.filename, frame.blur_score)
                    } else {
                        format!("Captured {} ({})", frame.filename, frame.warnings.join("; "))
                    };
                    let lvl = if frame.quality_grade == "good" {
                        "INFO"
                    } else {
                        "WARN"
                    };
                    self.state.push_log(lvl, "Scanner", note);
                    if let Some(pos) = self
                        .subsystems
                        .scanning
                        .frames
                        .iter()
                        .position(|f| f.frame_id == frame.frame_id)
                    {
                        self.subsystems.scanning.frames[pos] = frame.clone();
                    } else {
                        self.subsystems.scanning.frames.push(frame.clone());
                    }
                    self.subsystems.scanning.last_capture_at = Some(Instant::now());
                    self.state.current_project.dirty = true;
                    if self.subsystems.scanning.auto_capture_running {
                        let wait = Duration::from_secs_f32(
                            self.subsystems.scanning.interval_seconds.max(0.5),
                        );
                        self.subsystems.scanning.next_auto_capture_at = Some(Instant::now() + wait);
                    }

                    // Advance automated 360° turntable state machine after burst capture finishes.
                    if let AutoTurntableState::Capturing { step_index, .. } =
                        self.subsystems.scanning.turntable_state
                    {
                        let next_index = step_index + 1;
                        if next_index < self.subsystems.scanning.turntable_schedule.len() {
                            let prev_angle = self.subsystems.scanning.turntable_schedule[step_index];
                            let next_angle = self.subsystems.scanning.turntable_schedule[next_index];
                            let delta = next_angle - prev_angle;
                            match self.subsystems.hardware.move_degrees(delta) {
                                Ok(()) => {
                                    self.subsystems.scanning.turntable_state =
                                        AutoTurntableState::WaitingMotorMove {
                                            step_index: next_index,
                                            target_angle_deg: next_angle,
                                        };
                                }
                                Err(err) => {
                                    let msg = err.user_message();
                                    self.subsystems.scanning.turntable_state =
                                        AutoTurntableState::Paused {
                                            step_index: next_index,
                                            reason: msg.clone(),
                                        };
                                    self.subsystems.scanning.last_error = Some(msg.clone());
                                    self.events.publish(AppEvent::Notification {
                                        level: NotificationLevel::Error,
                                        message: msg,
                                    });
                                }
                            }
                        } else {
                            self.subsystems.scanning.turntable_state = AutoTurntableState::Idle;
                            let _ = self.subsystems.hardware.set_running(false);
                            self.events.publish(AppEvent::FinishScanSessionRequested);
                        }
                    }

                    let target = self.subsystems.scanning.target_frames.max(1);
                    let cur_count = self.subsystems.scanning.frames.len();
                    self.state.current_operation =
                        format!("Scanning ({cur_count}/{target} frames)");
                    self.state.operation_progress =
                        OperationProgress::Determinate((cur_count as f32 / target as f32).min(1.0));
                    self.events.publish(AppEvent::ScanFrameCaptured(frame));
                }
            }
            "frame_deleted" => {
                if let Some(frame_id) = resp.payload.get("frame_id").and_then(|v| v.as_str()) {
                    let id = frame_id.to_string();
                    self.subsystems.scanning.frames.retain(|f| f.frame_id != id);
                    self.state
                        .push_log("INFO", "Scanner", format!("Deleted captured frame '{id}'"));
                    self.events.publish(AppEvent::ScanFrameDeleted { frame_id: id });
                }
            }
            "scan_session_finished" => {
                let scan_id = resp
                    .payload
                    .get("scan_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scan")
                    .to_string();
                let session_dir = resp
                    .payload
                    .get("session_dir")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let frame_count = resp
                    .payload
                    .get("frame_count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let good_frame_count = resp
                    .payload
                    .get("good_frame_count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let ready = resp
                    .payload
                    .get("ready_for_reconstruction")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                self.subsystems.scanning.auto_capture_running = false;
                self.subsystems.scanning.next_auto_capture_at = None;
                self.subsystems.scanning.capture_in_flight = false;
                self.subsystems.scanning.turntable_state = AutoTurntableState::Idle;
                self.subsystems.scanning.status = ScanSessionStatus::Completed {
                    scan_id: scan_id.clone(),
                    session_dir: session_dir.clone(),
                    frame_count,
                    good_frame_count,
                    ready_for_reconstruction: ready,
                };
                if !session_dir.is_empty() {
                    self.events.publish(AppEvent::ValidateScanDatasetRequested {
                        scan_dir: session_dir.clone(),
                    });
                }
                self.state.current_project.scan_count += 1;
                self.state.current_operation = "Idle".to_string();
                self.state.operation_progress = OperationProgress::Idle;
                self.state.push_log(
                    "INFO",
                    "Scanner",
                    format!("Saved scan '{scan_id}' ({frame_count} frames) to {session_dir}"),
                );
                self.events.publish(AppEvent::Notification {
                    level: NotificationLevel::Success,
                    message: format!("Scan '{scan_id}' saved ({frame_count} frames) in {session_dir}"),
                });
                self.subsystems
                    .reconstruction
                    .refresh_saved_scans(std::path::Path::new(&self.state.config.paths.scans_dir));
                self.events.publish(AppEvent::ScanSessionFinished {
                    scan_id,
                    frame_count,
                });
            }
            "scan_session_cancelled" => {
                self.subsystems.scanning.reset_to_idle();
                self.state.current_operation = "Idle".to_string();
                self.state.operation_progress = OperationProgress::Idle;
                self.state.push_log(
                    "INFO",
                    "Scanner",
                    "Scan session cancelled (any captured images were preserved on disk)",
                );
                self.events.publish(AppEvent::ScanSessionCancelled);
            }
            "reconstruction_started" => {
                let scan_id = resp
                    .payload
                    .get("scan_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scan")
                    .to_string();
                self.subsystems.reconstruction.state = ReconstructionRunState::Running {
                    scan_id: scan_id.clone(),
                    stage_index: 1,
                    stage_name: "Starting".to_string(),
                    message: "Initializing COLMAP + Open3D pipeline...".to_string(),
                    progress: None,
                    registered_images: None,
                    total_images: None,
                };
                self.state.current_operation = format!("Reconstructing {scan_id}...");
                self.state.operation_progress = OperationProgress::Indeterminate;
                self.state.push_log(
                    "INFO",
                    "Reconstruction",
                    format!("Started 3D reconstruction for '{scan_id}'"),
                );
            }
            "reconstruction_progress" => {
                let stage_index = resp
                    .payload
                    .get("stage_index")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as usize;
                let stage_name = resp
                    .payload
                    .get("stage_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Processing")
                    .to_string();
                let message = resp
                    .payload
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let progress = resp
                    .payload
                    .get("progress")
                    .and_then(|v| v.as_f64())
                    .map(|p| p as f32);
                let registered_images = resp
                    .payload
                    .get("registered_images")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize);
                let total_images = resp
                    .payload
                    .get("total_images")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize);

                let scan_id = match &self.subsystems.reconstruction.state {
                    ReconstructionRunState::Running { scan_id, .. } => scan_id.clone(),
                    _ => "scan".to_string(),
                };
                self.state.current_operation = format!("Reconstructing: {stage_name}");
                self.state.operation_progress = match progress {
                    Some(p) => OperationProgress::Determinate(p),
                    None => OperationProgress::Indeterminate,
                };
                self.subsystems.reconstruction.state = ReconstructionRunState::Running {
                    scan_id,
                    stage_index,
                    stage_name,
                    message,
                    progress,
                    registered_images,
                    total_images,
                };
            }
            "reconstruction_completed" => {
                let value = serde_json::Value::Object(resp.payload.into_iter().collect());
                if let Ok(report) = serde_json::from_value::<ReconstructionReport>(value) {
                    let scan_id = report.scan_id.clone();
                    self.subsystems.reconstruction.last_report = Some(report.clone());
                    self.subsystems.reconstruction.state =
                        ReconstructionRunState::Completed(report.clone());
                    self.subsystems.reconstruction.refresh_saved_scans(
                        std::path::Path::new(&self.state.config.paths.scans_dir),
                    );
                    self.state.current_operation = "Idle".to_string();
                    self.state.operation_progress = OperationProgress::Idle;

                    let pc_path = report.point_cloud_path.as_deref().map(std::path::Path::new);
                    let mesh_path = report.mesh_path.as_deref().map(std::path::Path::new);
                    match self
                        .subsystems
                        .rendering
                        .load_model_files(scan_id.clone(), pc_path, mesh_path)
                    {
                        Ok(_) => {
                            self.subsystems.presets.active_preset_id = None;
                            self.state.current_project.loaded_model = Some(scan_id.clone());
                        }
                        Err(err) => {
                            self.subsystems.rendering.last_error = Some(err.user_message());
                        }
                    }

                    let summary = format!(
                        "Reconstructed '{scan_id}': {} pts, {} tris ({}/{} views registered, {:.1}s)",
                        report.point_count,
                        report.triangle_count,
                        report.registered_images,
                        report.total_images,
                        report.elapsed_seconds
                    );
                    self.state.push_log("INFO", "Reconstruction", &summary);
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Success,
                        message: summary,
                    });
                }
            }
            _ => {}
        }
    }

    fn process_events(
        &mut self,
        egui_ctx: &egui::Context,
        render_state: Option<&eframe::egui_wgpu::RenderState>,
    ) {
        for _ in 0..8 {
            let batch = self.events.drain();
            if batch.is_empty() {
                break;
            }

            for event in batch {
                self.handle_shell_event(&event, egui_ctx, render_state);
                let mut ctx = ModuleContext {
                    state: &mut self.state,
                    events: &mut self.events,
                    tasks: &mut self.tasks,
                    subsystems: &mut self.subsystems,
                    render_state,
                };
                self.registry.dispatch_event(&event, &mut ctx);
            }
        }
    }

    fn handle_shell_event(
        &mut self,
        event: &AppEvent,
        egui_ctx: &egui::Context,
        render_state: Option<&eframe::egui_wgpu::RenderState>,
    ) {
        update_python_status(&mut self.state.python_status, event);

        match event {
            AppEvent::NavigateToModule(target) => {
                if self.registry.contains(target) {
                    if self.state.active_module_id != *target {
                        tracing::debug!(from = %self.state.active_module_id, to = %target, "Navigating to module");
                        self.state.active_module_id = target.clone();
                    }
                    if let Some(module) = self.registry.get_mut(target) {
                        let mut ctx = ModuleContext {
                            state: &mut self.state,
                            events: &mut self.events,
                            tasks: &mut self.tasks,
                            subsystems: &mut self.subsystems,
                            render_state,
                        };
                        module.on_activate(&mut ctx);
                    }
                } else {
                    let err = AppError::ModuleNotFound(target.clone());
                    let msg = err.user_message();
                    tracing::error!(error = %err, "Navigation failed");
                    self.state.push_log("ERROR", "Navigation", &msg);
                    self.state.banner = Some((NotificationLevel::Error, msg));
                }
            }
            AppEvent::ThemeChanged(mode) => {
                self.state.theme = *mode;
                self.state.config.app.theme = mode.as_str().to_string();
                ui::theme::apply_theme(egui_ctx, *mode);
            }
            AppEvent::SaveCurrentProjectRequested => {
                self.state.push_log(
                    "INFO",
                    "Project",
                    "Save requested (full 3DScannerProject persistence is scheduled for Milestone 6)",
                );
                self.state.banner = Some((
                    NotificationLevel::Info,
                    "Project persistence (project.json + scan archive) is implemented in Milestone 6."
                        .to_string(),
                ));
            }
            AppEvent::PythonEngineStatusRequested => {
                let rt = self.tasks.runtime_handle();
                match self.subsystems.vision.start_worker(
                    &self.state.config.python,
                    &rt,
                    Some(egui_ctx.clone()),
                ) {
                    Ok(()) => {
                        self.state
                            .push_log("INFO", "PythonEngine", "Started persistent Python worker");
                    }
                    Err(err) => {
                        let msg = err.user_message();
                        tracing::warn!(error = %err, "Python worker failed to start");
                        self.state.push_log("ERROR", "PythonEngine", &msg);
                        self.events.publish(AppEvent::PythonEngineFailed(msg));
                    }
                }
            }
            AppEvent::PythonEngineReady {
                python_version,
                protocol_version,
            } => {
                let msg = format!("Python {python_version} ready (protocol v{protocol_version})");
                tracing::info!(%python_version, %protocol_version, "Python engine verified");
                self.state.push_log("INFO", "PythonEngine", msg);
            }
            AppEvent::PythonEngineFailed(err) => {
                tracing::error!(error = %err, "Python engine check failed");
                self.state.push_log("ERROR", "PythonEngine", err);
            }
            AppEvent::DetectCamerasRequested => {
                if !self.subsystems.vision.is_worker_running() {
                    self.events.publish(AppEvent::PythonEngineStatusRequested);
                } else if let Err(err) = self
                    .subsystems
                    .vision
                    .send_command("detect_cameras", serde_json::json!({}))
                {
                    let msg = err.user_message();
                    self.subsystems.camera.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Camera", &msg);
                }
            }
            AppEvent::StartCameraRequested {
                device_id,
                width,
                height,
                fps,
            } => {
                let label = self
                    .subsystems
                    .camera
                    .devices()
                    .iter()
                    .find(|d| &d.device_id == device_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| device_id.clone());
                self.state.camera_status = CameraConnectionStatus::Connecting {
                    device_name: label,
                };
                self.subsystems.camera.last_error = None;

                if let Err(err) = self.subsystems.vision.send_command(
                    "start_camera",
                    serde_json::json!({
                        "device_id": device_id,
                        "width": width,
                        "height": height,
                        "fps": fps,
                    }),
                ) {
                    let msg = err.user_message();
                    self.state.camera_status = CameraConnectionStatus::Error(msg.clone());
                    self.subsystems.camera.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Camera", &msg);
                }
            }
            AppEvent::StopCameraRequested => {
                self.subsystems.camera.stop_stream();
                self.state.camera_status = CameraConnectionStatus::Disconnected;
                if self.subsystems.vision.is_worker_running() {
                    let _ = self
                        .subsystems
                        .vision
                        .send_command("stop_camera", serde_json::json!({}));
                }
            }
            AppEvent::UpdateCameraControlsRequested {
                brightness,
                contrast,
                exposure,
                focus,
                autofocus,
            } => {
                if let Err(err) = self.subsystems.vision.send_command(
                    "update_camera_settings",
                    serde_json::json!({
                        "brightness": brightness,
                        "contrast": contrast,
                        "exposure": exposure,
                        "focus": focus,
                        "autofocus": autofocus,
                    }),
                ) {
                    self.state.push_log("ERROR", "Camera", err.user_message());
                }
            }
            AppEvent::LockTargetPointRequested { x, y } => {
                if let Err(err) = self.subsystems.vision.send_command(
                    "lock_target_point",
                    serde_json::json!({ "x": x, "y": y }),
                ) {
                    self.state.push_log("ERROR", "TargetLock", err.user_message());
                }
            }
            AppEvent::LockTargetBoxRequested { x, y, w, h } => {
                if let Err(err) = self.subsystems.vision.send_command(
                    "lock_target_box",
                    serde_json::json!({ "x": x, "y": y, "w": w, "h": h }),
                ) {
                    self.state.push_log("ERROR", "TargetLock", err.user_message());
                }
            }
            AppEvent::ClearTargetRequested => {
                self.subsystems.camera.target_lock.locked = false;
                self.subsystems.camera.target_lock.bbox = None;
                self.subsystems.camera.target_lock.status = "unlocked".to_string();
                if self.subsystems.vision.is_worker_running() {
                    let _ = self
                        .subsystems
                        .vision
                        .send_command("clear_target", serde_json::json!({}));
                }
            }
            AppEvent::SetPolyhedronRecognitionRequested {
                enabled,
                expected_lateral_faces,
            } => {
                self.subsystems.camera.polyhedron.enabled = *enabled;
                if let Some(count) = expected_lateral_faces {
                    self.subsystems.camera.polyhedron.expected_lateral_faces = (*count).clamp(3, 12);
                    self.subsystems.camera.polyhedron.reset_detection();
                } else if !*enabled {
                    self.subsystems.camera.polyhedron.reset_detection();
                }
                if self.subsystems.vision.is_worker_running() {
                    let _ = self.subsystems.vision.send_command(
                        "set_polyhedron_recognition",
                        serde_json::json!({
                            "enabled": enabled,
                            "expected_lateral_faces": self.subsystems.camera.polyhedron.expected_lateral_faces,
                        }),
                    );
                }
            }
            AppEvent::StartScanSessionRequested => {
                if !self.state.camera_status.is_connected() {
                    let msg = "Connect and start a camera in Camera Studio before scanning.";
                    self.subsystems.scanning.last_error = Some(msg.to_string());
                    self.state.push_log("WARN", "Scanner", msg);
                    return;
                }
                if self.subsystems.scanning.selected_mode == ScanMode::AutomatedTurntable
                    && !self.subsystems.hardware.is_connected()
                {
                    let msg = "Connect YOLO UNO turntable controller (Grove A3-A2) before starting an Automated 360° Turntable Scan.";
                    self.subsystems.scanning.last_error = Some(msg.to_string());
                    self.state.push_log("WARN", "Scanner", msg);
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Warning,
                        message: msg.to_string(),
                    });
                    return;
                }
                let scans_root = PathBuf::from(&self.state.config.paths.scans_dir);
                let _ = std::fs::create_dir_all(&scans_root);
                let scan_id = ScanningSubsystem::next_scan_id(&scans_root);
                let session_dir = scans_root.join(&scan_id);

                let (res_w, res_h) = self
                    .subsystems
                    .camera
                    .actual_resolution
                    .unwrap_or(self.subsystems.camera.settings.resolution);
                let scan_config = serde_json::json!({
                    "rotation_range": self.subsystems.scanning.rotation_range_deg,
                    "angle_step": self.subsystems.scanning.angle_step_deg,
                    "capture_frames": self.subsystems.scanning.capture_burst_frames,
                    "settle_time_ms": self.subsystems.scanning.settle_time_ms,
                    "camera_resolution": [res_w, res_h],
                    "auto_segmentation": self.subsystems.scanning.auto_segmentation,
                    "reconstruction_method": self.subsystems.reconstruction.pipeline.protocol_name(),
                    "rev_duration_ms": self.subsystems.hardware.rev_duration_ms,
                });

                self.subsystems.scanning.status = ScanSessionStatus::Starting;
                self.subsystems.scanning.last_error = None;
                if let Err(err) = self.subsystems.vision.send_command(
                    "start_capture_session",
                    serde_json::json!({
                        "scan_id": scan_id,
                        "session_dir": session_dir.display().to_string(),
                        "mode": self.subsystems.scanning.selected_mode.protocol_name(),
                        "blur_threshold": self.subsystems.scanning.blur_threshold,
                        "scan_config": scan_config,
                    }),
                ) {
                    let msg = err.user_message();
                    self.subsystems.scanning.status = ScanSessionStatus::Idle;
                    self.subsystems.scanning.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Scanner", &msg);
                }
            }
            AppEvent::CaptureBackgroundReferenceRequested => {
                if let Err(err) = self
                    .subsystems
                    .vision
                    .send_command("capture_background_reference", serde_json::json!({}))
                {
                    let msg = err.user_message();
                    self.subsystems.scanning.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Scanner", &msg);
                }
            }
            AppEvent::ClearBackgroundReferenceRequested => {
                let _ = self
                    .subsystems
                    .vision
                    .send_command("clear_background_reference", serde_json::json!({}));
            }
            AppEvent::CaptureAngleBurstRequested {
                capture_index,
                commanded_angle_deg,
                actual_angle_deg,
            } => {
                if !self.subsystems.scanning.is_active() || self.subsystems.scanning.capture_in_flight {
                    return;
                }
                self.subsystems.scanning.capture_in_flight = true;
                if let Err(err) = self.subsystems.vision.send_command(
                    "capture_angle_burst",
                    serde_json::json!({
                        "capture_index": capture_index,
                        "commanded_angle_deg": commanded_angle_deg,
                        "actual_angle_deg": actual_angle_deg,
                        "capture_frames": self.subsystems.scanning.capture_burst_frames,
                        "blur_threshold": self.subsystems.scanning.blur_threshold,
                        "auto_segmentation": self.subsystems.scanning.auto_segmentation,
                    }),
                ) {
                    self.subsystems.scanning.capture_in_flight = false;
                    let msg = err.user_message();
                    self.subsystems.scanning.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Scanner", &msg);
                }
            }
            AppEvent::RetakeAngleRequested { angle_deg } => {
                if !self.subsystems.scanning.is_active() || self.subsystems.scanning.capture_in_flight {
                    return;
                }
                let idx = self
                    .subsystems
                    .scanning
                    .turntable_schedule
                    .iter()
                    .position(|a| (*a - *angle_deg).abs() < 0.25)
                    .unwrap_or(self.subsystems.scanning.frames.len());
                self.events.publish(AppEvent::CaptureAngleBurstRequested {
                    capture_index: idx,
                    commanded_angle_deg: *angle_deg,
                    actual_angle_deg: Some(self.subsystems.hardware.current_angle_deg),
                });
            }
            AppEvent::PauseAutomatedScanRequested => {
                let _ = self.subsystems.hardware.set_running(false);
                if let AutoTurntableState::WaitingMotorMove { step_index, .. }
                | AutoTurntableState::Settling { step_index, .. }
                | AutoTurntableState::Capturing { step_index, .. } =
                    self.subsystems.scanning.turntable_state
                {
                    self.subsystems.scanning.turntable_state = AutoTurntableState::Paused {
                        step_index,
                        reason: "Paused by user".to_string(),
                    };
                }
            }
            AppEvent::ResumeAutomatedScanRequested => {
                if let AutoTurntableState::Paused { step_index, .. } =
                    self.subsystems.scanning.turntable_state
                {
                    if let Some(&target_angle) =
                        self.subsystems.scanning.turntable_schedule.get(step_index)
                    {
                        self.subsystems.scanning.last_error = None;
                        let settle = Duration::from_millis(self.subsystems.scanning.settle_time_ms);
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Settling {
                            step_index,
                            target_angle_deg: target_angle,
                            capture_at: Instant::now() + settle,
                        };
                    }
                }
            }
            AppEvent::ValidateScanDatasetRequested { scan_dir } => {
                if let Err(err) = self.subsystems.vision.send_command(
                    "validate_scan_dataset",
                    serde_json::json!({
                        "scan_dir": scan_dir,
                        "blur_threshold": self.subsystems.scanning.blur_threshold.min(60.0),
                    }),
                ) {
                    self.state.push_log("ERROR", "Scanner", err.user_message());
                }
            }
            AppEvent::CaptureFrameRequested => {
                if !self.subsystems.scanning.is_active() || self.subsystems.scanning.capture_in_flight {
                    return;
                }
                self.subsystems.scanning.capture_in_flight = true;
                if let Err(err) = self.subsystems.vision.send_command(
                    "capture_frame",
                    serde_json::json!({
                        "blur_threshold": self.subsystems.scanning.blur_threshold,
                    }),
                ) {
                    self.subsystems.scanning.capture_in_flight = false;
                    let msg = err.user_message();
                    self.subsystems.scanning.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Scanner", &msg);
                }
            }
            AppEvent::DeleteCapturedFrameRequested { frame_id } => {
                if let Err(err) = self.subsystems.vision.send_command(
                    "delete_captured_frame",
                    serde_json::json!({ "frame_id": frame_id }),
                ) {
                    self.state.push_log("ERROR", "Scanner", err.user_message());
                }
            }
            AppEvent::FinishScanSessionRequested => {
                self.subsystems.scanning.auto_capture_running = false;
                self.subsystems.scanning.next_auto_capture_at = None;
                if let Err(err) = self
                    .subsystems
                    .vision
                    .send_command("finish_capture_session", serde_json::json!({}))
                {
                    self.state.push_log("ERROR", "Scanner", err.user_message());
                }
            }
            AppEvent::CancelScanSessionRequested => {
                self.subsystems.scanning.auto_capture_running = false;
                self.subsystems.scanning.next_auto_capture_at = None;
                self.subsystems.scanning.turntable_state = AutoTurntableState::Idle;
                let _ = self.subsystems.hardware.set_running(false);
                if self.subsystems.vision.is_worker_running() {
                    let _ = self
                        .subsystems
                        .vision
                        .send_command("cancel_capture_session", serde_json::json!({}));
                } else {
                    self.subsystems.scanning.reset_to_idle();
                }
            }
            AppEvent::ConfirmActionExecuted(ConfirmAction::CancelScanSession) => {
                self.events.publish(AppEvent::CancelScanSessionRequested);
            }
            AppEvent::StartReconstructionRequested { scan_dir } => {
                if self.subsystems.reconstruction.is_running() {
                    return;
                }
                let mesh_method = self.subsystems.reconstruction.mesh_method.protocol_name();
                let use_masks = self.subsystems.reconstruction.use_target_masks;
                let pipeline = self.subsystems.reconstruction.pipeline.protocol_name();
                if let Err(err) = self.subsystems.vision.send_command(
                    "start_reconstruction",
                    serde_json::json!({
                        "scan_dir": scan_dir,
                        "mesh_method": mesh_method,
                        "use_target_masks": use_masks,
                        "pipeline": pipeline,
                    }),
                ) {
                    let msg = err.user_message();
                    self.subsystems.reconstruction.state =
                        ReconstructionRunState::Failed(msg.clone());
                    self.state.push_log("ERROR", "Reconstruction", &msg);
                }
            }
            AppEvent::CancelReconstructionRequested => {
                if self.subsystems.vision.is_worker_running() {
                    let _ = self
                        .subsystems
                        .vision
                        .send_command("cancel_task", serde_json::json!({}));
                }
            }
            AppEvent::LoadScanModelRequested { scan_id } => {
                self.subsystems
                    .reconstruction
                    .refresh_saved_scans(std::path::Path::new(&self.state.config.paths.scans_dir));
                let found = self
                    .subsystems
                    .reconstruction
                    .saved_scans
                    .iter()
                    .find(|s| s.scan_id == *scan_id)
                    .cloned();
                if let Some(scan) = found {
                    // Load report.json if present for inspector stats/warnings.
                    let report_path = scan.scan_dir.join("reconstruction").join("report.json");
                    if let Ok(raw) = std::fs::read_to_string(&report_path) {
                        if let Ok(rep) = serde_json::from_str::<ReconstructionReport>(&raw) {
                            self.subsystems.reconstruction.last_report = Some(rep);
                        }
                    }
                    match self.subsystems.rendering.load_model_files(
                        scan.scan_id.clone(),
                        scan.point_cloud_path.as_deref(),
                        scan.mesh_path.as_deref(),
                    ) {
                        Ok(_) => {
                            self.subsystems.presets.active_preset_id = None;
                            self.state.current_project.loaded_model = Some(scan.scan_id.clone());
                            self.state.push_log(
                                "INFO",
                                "3DViewer",
                                format!("Loaded 3D model for '{}'", scan.scan_id),
                            );
                        }
                        Err(err) => {
                            let msg = err.user_message();
                            self.subsystems.rendering.last_error = Some(msg.clone());
                            self.state.push_log("ERROR", "3DViewer", &msg);
                        }
                    }
                }
            }
            AppEvent::LoadPresetModelRequested { preset_id } => {
                let presets_cache =
                    PathBuf::from(&self.state.config.paths.models_dir).join("presets");
                let _ = self.subsystems.presets.discover_manifest_presets(&presets_cache);
                match self
                    .subsystems
                    .presets
                    .load_preset_model(preset_id, Some(&presets_cache))
                {
                    Ok(model) => {
                        let name = model.name.clone();
                        let pts = model.points.len();
                        let tris = model.mesh_triangles.len();
                        self.subsystems.rendering.load_loaded_model(model);
                        self.subsystems.presets.selected_preset_id = preset_id.clone();
                        self.subsystems.presets.active_preset_id = Some(preset_id.clone());
                        self.state.current_project.loaded_model = Some(name.clone());
                        let summary =
                            format!("Loaded preset '{name}' ({pts} pts, {tris} tris)");
                        self.state.push_log("INFO", "3DViewer", &summary);
                        self.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Info,
                            message: summary,
                        });
                    }
                    Err(err) => {
                        let msg = err.user_message();
                        self.subsystems.rendering.last_error = Some(msg.clone());
                        self.state.push_log("ERROR", "3DViewer", &msg);
                        self.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Error,
                            message: msg,
                        });
                    }
                }
            }
            AppEvent::RefreshSerialPortsRequested => match self.subsystems.hardware.refresh_ports() {
                Ok(ports) => {
                    let count = ports.len();
                    self.state.push_log(
                        "INFO",
                        "Hardware",
                        format!("Detected {count} serial port(s)"),
                    );
                }
                Err(err) => {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            },
            AppEvent::ConnectTurntableRequested { port } => {
                match self.subsystems.hardware.connect(port) {
                    Ok(()) => {
                        let baud_rate = self.subsystems.hardware.baud_rate;
                        self.state.push_log(
                            "INFO",
                            "Hardware",
                            format!("Connected turntable controller on {port} @ {baud_rate} baud"),
                        );
                        self.events.publish(AppEvent::HardwareConnected {
                            port: port.clone(),
                            baud_rate,
                        });
                        self.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Success,
                            message: format!("Turntable connected on {port}"),
                        });
                    }
                    Err(err) => {
                        let msg = err.user_message();
                        self.state.push_log("ERROR", "Hardware", &msg);
                        self.events.publish(AppEvent::HardwareError(msg.clone()));
                        self.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Error,
                            message: msg,
                        });
                    }
                }
            }
            AppEvent::DisconnectTurntableRequested => {
                self.subsystems.hardware.disconnect();
                self.state
                    .push_log("INFO", "Hardware", "Disconnected turntable controller");
                self.events.publish(AppEvent::HardwareDisconnected {
                    reason: Some("Disconnected by user".to_string()),
                });
            }
            AppEvent::SetTurntableSpeedRequested { speed_pct, force } => {
                if let Err(err) = self
                    .subsystems
                    .hardware
                    .set_speed_percent(*speed_pct, *force)
                {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::SetTurntableDirectionRequested { direction } => {
                if let Err(err) = self.subsystems.hardware.set_direction(*direction) {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::SetTurntableRunningRequested { running } => {
                if let Err(err) = self.subsystems.hardware.set_running(*running) {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::SetTurntableRevDurationRequested { rev_ms } => {
                if let Err(err) = self.subsystems.hardware.set_rev_duration_ms(*rev_ms) {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::MoveTurntableDegreesRequested { delta_deg } => {
                if let Err(err) = self.subsystems.hardware.move_degrees(*delta_deg) {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::PulseTurntableMsRequested { ms } => {
                if let Err(err) = self.subsystems.hardware.pulse_ms(*ms) {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::ZeroTurntablePositionRequested => {
                if let Err(err) = self.subsystems.hardware.zero_position() {
                    let msg = err.user_message();
                    self.state.push_log("ERROR", "Hardware", &msg);
                    self.events.publish(AppEvent::HardwareError(msg));
                }
            }
            AppEvent::ExportModelRequested => {
                let Some(model) = &self.subsystems.rendering.loaded_model else {
                    let msg = "Load or reconstruct a 3D model before exporting.".to_string();
                    self.subsystems.export.last_error = Some(msg.clone());
                    self.events.publish(AppEvent::Notification {
                        level: NotificationLevel::Warning,
                        message: msg,
                    });
                    return;
                };
                let ext = self.subsystems.export.selected_format.extension();
                let stem = self.subsystems.export.filename.trim();
                let safe_stem = if stem.is_empty() {
                    model.name.as_str()
                } else {
                    stem
                };
                let out_path = PathBuf::from(&self.subsystems.export.output_dir)
                    .join(format!("{safe_stem}.{ext}"));
                self.subsystems.export.in_progress = true;
                self.subsystems.export.last_error = None;
                if let Err(err) = self.subsystems.vision.send_command(
                    "export_model",
                    serde_json::json!({
                        "mesh_path": model.mesh_path,
                        "point_cloud_path": model.point_cloud_path,
                        "output_path": out_path.display().to_string(),
                        "format": ext,
                    }),
                ) {
                    self.subsystems.export.in_progress = false;
                    let msg = err.user_message();
                    self.subsystems.export.last_error = Some(msg.clone());
                    self.state.push_log("ERROR", "Export", &msg);
                }
            }
            AppEvent::TaskStarted { task_id, label } => {
                tracing::info!(task_id, label = %label, "Background task started");
                self.state
                    .push_log("INFO", "TaskManager", format!("Started #{task_id}: {label}"));
            }
            AppEvent::TaskCompleted { task_id, message } => {
                tracing::info!(task_id, message = %message, "Background task completed");
                self.state
                    .push_log("INFO", "TaskManager", format!("Completed #{task_id}: {message}"));
            }
            AppEvent::TaskFailed { task_id, error } => {
                tracing::warn!(task_id, error = %error, "Background task failed");
                self.state
                    .push_log("WARN", "TaskManager", format!("Task #{task_id}: {error}"));
            }
            AppEvent::LogMessage {
                level,
                source,
                message,
            } => {
                self.state.push_log(level, source, message);
            }
            AppEvent::Notification { level, message } => {
                self.state.banner = Some((*level, message.clone()));
            }
            _ => {}
        }
    }
}

impl eframe::App for ScannerStudioApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let render_state = frame.wgpu_render_state();

        self.tasks.poll(&mut self.events, &mut self.state);
        self.poll_python_worker(ctx);
        if self.subsystems.hardware.is_connected() {
            let _ = self.subsystems.hardware.poll_serial_line();
            if let Some(timeout_msg) = self.subsystems.hardware.check_move_timeout() {
                self.state.push_log("ERROR", "Hardware", &timeout_msg);
                if let AutoTurntableState::WaitingMotorMove { step_index, .. } =
                    self.subsystems.scanning.turntable_state
                {
                    self.subsystems.scanning.turntable_state = AutoTurntableState::Paused {
                        step_index,
                        reason: timeout_msg.clone(),
                    };
                    self.subsystems.scanning.last_error = Some(timeout_msg.clone());
                }
                self.events.publish(AppEvent::Notification {
                    level: NotificationLevel::Error,
                    message: timeout_msg,
                });
            }
        }

        // Drive synchronized single-axis automated 360° turntable scan state machine.
        if self.subsystems.scanning.is_active()
            && self.subsystems.scanning.selected_mode == ScanMode::AutomatedTurntable
        {
            match self.subsystems.scanning.turntable_state.clone() {
                AutoTurntableState::WaitingMotorMove {
                    step_index,
                    target_angle_deg,
                } => {
                    if !self.subsystems.hardware.is_connected() {
                        let msg = "YOLO UNO disconnected during automated scan.".to_string();
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Paused {
                            step_index,
                            reason: msg.clone(),
                        };
                        self.subsystems.scanning.last_error = Some(msg.clone());
                        self.events.publish(AppEvent::Notification {
                            level: NotificationLevel::Error,
                            message: msg,
                        });
                    } else if self.subsystems.hardware.take_move_done() {
                        let settle =
                            Duration::from_millis(self.subsystems.scanning.settle_time_ms);
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Settling {
                            step_index,
                            target_angle_deg,
                            capture_at: Instant::now() + settle,
                        };
                    }
                }
                AutoTurntableState::Settling {
                    step_index,
                    target_angle_deg,
                    capture_at,
                } => {
                    if !self.state.camera_status.is_connected() {
                        let msg = "Camera disconnected during automated scan.".to_string();
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Paused {
                            step_index,
                            reason: msg.clone(),
                        };
                        self.subsystems.scanning.last_error = Some(msg);
                    } else if Instant::now() >= capture_at
                        && !self.subsystems.scanning.capture_in_flight
                        && !self.subsystems.hardware.is_moving
                    {
                        self.subsystems.scanning.turntable_state = AutoTurntableState::Capturing {
                            step_index,
                            target_angle_deg,
                        };
                        self.events.publish(AppEvent::CaptureAngleBurstRequested {
                            capture_index: step_index,
                            commanded_angle_deg: target_angle_deg,
                            actual_angle_deg: Some(self.subsystems.hardware.current_angle_deg),
                        });
                    }
                }
                AutoTurntableState::Idle
                | AutoTurntableState::Capturing { .. }
                | AutoTurntableState::Paused { .. } => {}
            }
        }

        // Drive automatic interval capture timer without blocking the UI thread.
        // If Target Lock is active and a locked object temporarily leaves frame, wait before capturing.
        let target_ok_for_auto = !(self.subsystems.camera.target_lock.enabled
            && self.subsystems.camera.target_lock.locked
            && self.subsystems.camera.target_lock.status == "lost");

        if self.subsystems.scanning.is_active()
            && self.subsystems.scanning.auto_capture_running
            && !self.subsystems.scanning.capture_in_flight
            && self.state.camera_status.is_connected()
            && target_ok_for_auto
        {
            if self.subsystems.camera.polyhedron.enabled
                && self.subsystems.camera.polyhedron.cycle_completed
            {
                let seen = self.subsystems.camera.polyhedron.seen_face_count;
                self.subsystems.scanning.auto_capture_running = false;
                self.subsystems.scanning.next_auto_capture_at = None;
                self.events.publish(AppEvent::Notification {
                    level: NotificationLevel::Success,
                    message: format!(
                        "360° horizontal rotation complete — all {seen} lateral faces captured! Click 'Finish & Save Dataset'."
                    ),
                });
            } else {
                let now = Instant::now();
                let interval_due = self
                    .subsystems
                    .scanning
                    .next_auto_capture_at
                    .map(|t| now >= t)
                    .unwrap_or(true);
                let cooldown_ok = self
                    .subsystems
                    .scanning
                    .last_capture_at
                    .map(|t| now.duration_since(t) >= Duration::from_millis(650))
                    .unwrap_or(true);
                let rotation_due = self.subsystems.camera.polyhedron.enabled
                    && self.subsystems.camera.polyhedron.detected
                    && self.subsystems.camera.polyhedron.should_auto_capture
                    && cooldown_ok;

                if interval_due || rotation_due {
                    self.subsystems.scanning.next_auto_capture_at = None;
                    self.events.publish(AppEvent::CaptureFrameRequested);
                }
            }
        }

        self.process_events(ctx, render_state);

        ui::topbar::render_topbar(ctx, &mut self.state, &mut self.events);
        ui::sidebar::render_sidebar(ctx, &self.state, &self.nav_items, &mut self.events);
        ui::statusbar::render_statusbar(ctx, &mut self.state, &mut self.events);

        {
            let mut module_ctx = ModuleContext {
                state: &mut self.state,
                events: &mut self.events,
                tasks: &mut self.tasks,
                subsystems: &mut self.subsystems,
                render_state,
            };
            ui::inspector::render_inspector(ctx, &mut self.registry, &mut module_ctx);
            ui::workspace::render_workspace(ctx, &mut self.registry, &mut module_ctx);
        }

        ui::components::confirm_dialog::render_confirm_dialog(
            ctx,
            &mut self.state,
            &mut self.events,
        );

        self.process_events(ctx, render_state);

        if self.state.active_task_count > 0
            || self.state.camera_status.is_connected()
            || self.subsystems.hardware.is_connected()
        {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    fn on_exit(&mut self) {
        self.subsystems.hardware.disconnect();
        self.subsystems.camera.stop_stream();
        self.subsystems.vision.shutdown();
    }
}
