use egui::{Frame, Margin, RichText, Stroke};

use crate::core::app_state::{
    AppState, CameraConnectionStatus, OperationProgress, PythonEngineStatus,
};
use crate::core::events::{AppEvent, EventBus};
use crate::ui::theme::ThemePalette;
use crate::utils::format_progress_percent;

pub fn render_statusbar(ctx: &egui::Context, state: &mut AppState, events: &mut EventBus) {
    let p = ThemePalette::for_mode(state.theme);
    let frame = Frame::new()
        .fill(p.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(Margin::symmetric(12, 5));

    egui::TopBottomPanel::bottom("bottom_status_bar")
        .exact_height(30.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                // Current operation + progress
                ui.label(
                    RichText::new(format!("Op: {}", state.current_operation))
                        .size(12.0)
                        .color(p.text_primary),
                );
                match state.operation_progress {
                    OperationProgress::Idle => {}
                    OperationProgress::Indeterminate => {
                        ui.spinner();
                    }
                    OperationProgress::Determinate(pct) => {
                        ui.add(
                            egui::ProgressBar::new(pct)
                                .desired_width(84.0)
                                .desired_height(12.0),
                        );
                        ui.label(
                            RichText::new(format_progress_percent(pct))
                                .small()
                                .color(p.text_secondary),
                        );
                    }
                }

                ui.separator();

                // Camera connection status
                let cam_color = match &state.camera_status {
                    CameraConnectionStatus::Connected { .. } => p.success,
                    CameraConnectionStatus::Connecting { .. } => p.accent,
                    CameraConnectionStatus::Disconnected => p.text_secondary,
                    CameraConnectionStatus::Error(_) => p.error,
                };
                ui.colored_label(cam_color, "●");
                ui.label(
                    RichText::new(format!("Camera: {}", state.camera_status.label()))
                        .size(12.0)
                        .color(p.text_primary),
                );

                ui.separator();

                // Python engine status
                let py_color = match &state.python_status {
                    PythonEngineStatus::Ready { .. } => p.success,
                    PythonEngineStatus::Starting => p.accent,
                    PythonEngineStatus::Stopped => p.text_secondary,
                    PythonEngineStatus::Error(_) => p.error,
                };
                ui.colored_label(py_color, "●");
                ui.label(
                    RichText::new(format!("Python: {}", state.python_status.label()))
                        .size(12.0)
                        .color(p.text_primary),
                );
                if matches!(
                    state.python_status,
                    PythonEngineStatus::Stopped | PythonEngineStatus::Error(_)
                ) && ui
                    .small_button("Verify")
                    .on_hover_text("Verify isolated Python engine handshake")
                    .clicked()
                {
                    events.publish(AppEvent::PythonEngineStatusRequested);
                }

                // Right-aligned: recent logs + error indicator + version
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("v{}", state.version))
                            .size(12.0)
                            .color(p.text_secondary),
                    );

                    ui.separator();

                    let log_label = format!("Logs ({})", state.recent_logs.len());
                    if ui
                        .small_button(log_label)
                        .on_hover_text("Toggle recent logs panel")
                        .clicked()
                    {
                        state.logs_drawer_open = !state.logs_drawer_open;
                    }

                    if let Some(err) = &state.last_error {
                        ui.label(
                            RichText::new(format!("Err: {err}"))
                                .small()
                                .color(p.error),
                        );
                    }
                });
            });
        });

    if state.logs_drawer_open {
        let mut open = state.logs_drawer_open;
        egui::Window::new("Recent Application Logs")
            .open(&mut open)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -38.0))
            .default_size(egui::vec2(520.0, 220.0))
            .show(ctx, |ui| {
                if let Some(err) = state.last_error.clone() {
                    let mut clear_err = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Last error: {err}")).small().color(p.error));
                        if ui.small_button("Clear Error").clicked() {
                            clear_err = true;
                        }
                    });
                    if clear_err {
                        state.last_error = None;
                    }
                    ui.separator();
                }

                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in &state.recent_logs {
                            let color = match entry.level.as_str() {
                                "ERROR" => p.error,
                                "WARN" => p.warning,
                                _ => p.accent,
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&entry.level)
                                        .monospace()
                                        .small()
                                        .strong()
                                        .color(color),
                                );
                                ui.label(
                                    RichText::new(format!("[{}]", entry.source))
                                        .monospace()
                                        .small()
                                        .color(p.text_secondary),
                                );
                                ui.label(RichText::new(&entry.message).small());
                            });
                        }
                    });
            });
        state.logs_drawer_open = open;
    }
}
