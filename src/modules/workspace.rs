use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::app_state::{CameraConnectionStatus, PythonEngineStatus};
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::core::task_manager::TaskState;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;
use crate::utils::format_progress_percent;

#[derive(Default)]
pub struct WorkspaceModule;

impl AppModule for WorkspaceModule {
    fn id(&self) -> &str {
        module_ids::WORKSPACE
    }

    fn title(&self) -> &str {
        "Workspace"
    }

    fn icon(&self) -> &str {
        "workspace"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::Primary
    }

    fn description(&self) -> &str {
        "Central studio overview, quick workflow navigation, and Python engine diagnostics."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        panel_header(
            ui,
            "Studio Workspace",
            self.description(),
            Some(("Milestone 1: Foundation", BadgeTone::Accent)),
        );

        ui.columns(3, |cols| {
            status_card(
                &mut cols[0],
                "Camera Subsystem",
                &ctx.state.camera_status.label(),
                match &ctx.state.camera_status {
                    CameraConnectionStatus::Connected { .. } => BadgeTone::Success,
                    CameraConnectionStatus::Error(_) => BadgeTone::Error,
                    _ => BadgeTone::Neutral,
                },
                "Open Camera Studio",
                || {
                    ctx.events.publish(AppEvent::NavigateToModule(
                        module_ids::CAMERA_STUDIO.to_string(),
                    ))
                },
            );

            status_card(
                &mut cols[1],
                "Python CV Engine",
                &ctx.state.python_status.label(),
                match &ctx.state.python_status {
                    PythonEngineStatus::Ready { .. } => BadgeTone::Success,
                    PythonEngineStatus::Starting => BadgeTone::Accent,
                    PythonEngineStatus::Error(_) => BadgeTone::Error,
                    PythonEngineStatus::Stopped => BadgeTone::Warning,
                },
                "Verify Python Engine",
                || ctx.events.publish(AppEvent::PythonEngineStatusRequested),
            );

            let model_text = ctx
                .state
                .current_project
                .loaded_model
                .as_deref()
                .unwrap_or("No model loaded");
            status_card(
                &mut cols[2],
                "3D Viewport & Project",
                model_text,
                BadgeTone::Neutral,
                "Open 3D Viewer",
                || {
                    ctx.events.publish(AppEvent::NavigateToModule(
                        module_ids::VIEWER_3D.to_string(),
                    ))
                },
            );
        });

        ui.add_space(16.0);

        // Quick workflow guide + background task status
        egui::Frame::new()
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Background Tasks & Engine Handshake")
                            .size(15.0)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Clear Finished").clicked() {
                            ctx.tasks.clear_finished();
                        }
                        if ui.button("Test Python Handshake").clicked() {
                            ctx.events.publish(AppEvent::PythonEngineStatusRequested);
                        }
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Click 'Test Python Handshake' to spawn the isolated python_engine/.venv worker asynchronously over JSON-Lines (initialize_engine -> shutdown) without blocking the UI.",
                    )
                    .size(12.5)
                    .color(p.text_secondary),
                );
                ui.add_space(10.0);

                let tasks = ctx.tasks.tasks().to_vec();
                if tasks.is_empty() {
                    ui.label(
                        RichText::new("No background tasks executed in this session yet.")
                            .small()
                            .color(p.text_secondary),
                    );
                } else {
                    for task in tasks.iter().rev().take(5) {
                        egui::Frame::new()
                            .fill(p.bg_main)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("#{} {}", task.id, task.label))
                                            .strong(),
                                    );
                                    let (label, tone) = match task.state {
                                        TaskState::Running => ("Running", BadgeTone::Accent),
                                        TaskState::Completed => ("Completed", BadgeTone::Success),
                                        TaskState::Failed => ("Failed", BadgeTone::Error),
                                        TaskState::Cancelled => ("Cancelled", BadgeTone::Warning),
                                    };
                                    status_badge(ui, label, tone);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if task.state == TaskState::Running
                                                && ui.small_button("Cancel").clicked()
                                            {
                                                ctx.tasks.cancel_task(task.id);
                                            }
                                            if let Some(pct) = task.progress {
                                                ui.label(
                                                    RichText::new(format_progress_percent(pct))
                                                        .small()
                                                        .color(p.text_secondary),
                                                );
                                            }
                                        },
                                    );
                                });
                                ui.label(
                                    RichText::new(&task.message)
                                        .small()
                                        .color(p.text_secondary),
                                );
                            });
                        ui.add_space(4.0);
                    }
                }
            });
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        ui.label(RichText::new("Workspace Summary").strong());
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Project: {}", ctx.state.current_project.name))
                .small()
                .color(p.text_secondary),
        );
        ui.label(
            RichText::new(format!("Scans: {}", ctx.state.current_project.scan_count))
                .small()
                .color(p.text_secondary),
        );
        ui.label(
            RichText::new(format!(
                "Renderer: {}",
                if ctx.render_state.is_some() {
                    "wgpu active"
                } else {
                    "wgpu pending"
                }
            ))
            .small()
            .color(p.text_secondary),
        );

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(RichText::new("Quick Navigation").strong());
        ui.add_space(6.0);
        if ui.button("Go to Scanner").clicked() {
            ctx.events
                .publish(AppEvent::NavigateToModule(module_ids::SCANNER.to_string()));
        }
        if ui.button("Go to Project Manager").clicked() {
            ctx.events.publish(AppEvent::NavigateToModule(
                module_ids::PROJECT_MANAGER.to_string(),
            ));
        }
    }
}

fn status_card(
    ui: &mut egui::Ui,
    heading: &str,
    value: &str,
    tone: BadgeTone,
    action_label: &str,
    on_click: impl FnOnce(),
) {
    let p = ThemePalette::from_ui(ui);
    egui::Frame::new()
        .fill(p.bg_main)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_height(106.0);
            ui.label(RichText::new(heading).size(12.0).color(p.text_secondary));
            ui.add_space(6.0);
            status_badge(ui, value, tone);
            ui.add_space(12.0);
            if ui.button(action_label).clicked() {
                on_click();
            }
        });
}
