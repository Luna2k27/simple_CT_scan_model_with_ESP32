use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::app_state::HardwareConnectionStatus;
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::core::task_manager::TaskState;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemeColors;
use crate::utils::format_progress_percent;

#[derive(Default)]
pub struct OverviewModule {
    simulate_failure: bool,
}

impl AppModule for OverviewModule {
    fn id(&self) -> &str {
        module_ids::OVERVIEW
    }

    fn title(&self) -> &str {
        "Overview"
    }

    fn icon(&self) -> &str {
        "overview"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::CoreWorkspace)
    }

    fn description(&self) -> &str {
        "Workstation summary, quick navigation, and background task orchestration."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        panel_header(
            ui,
            "Workspace Overview",
            self.description(),
            Some(("v0.1.0 Foundation", BadgeTone::Accent)),
        );

        // Top summary row
        ui.columns(3, |cols| {
            summary_card(
                &mut cols[0],
                "Hardware Status",
                &ctx.state.hardware_status.label(),
                match &ctx.state.hardware_status {
                    HardwareConnectionStatus::Connected { .. } => BadgeTone::Success,
                    HardwareConnectionStatus::Error(_) => BadgeTone::Error,
                    _ => BadgeTone::Neutral,
                },
                "Open Hardware Manager",
                || ctx.events.publish(AppEvent::NavigateToModule(module_ids::HARDWARE_MANAGER.into())),
            );

            let project_detail = match ctx.state.current_project.point_count {
                Some(pts) => format!("{} ({pts} pts)", ctx.state.current_project.name),
                None => format!("{} (no data loaded)", ctx.state.current_project.name),
            };
            summary_card(
                &mut cols[1],
                "Active Project",
                &project_detail,
                BadgeTone::Neutral,
                "Open Data Manager",
                || ctx.events.publish(AppEvent::NavigateToModule(module_ids::DATA_MANAGER.into())),
            );

            let task_summary = format!("{} running", ctx.state.active_task_count);
            summary_card(
                &mut cols[2],
                "Background Tasks",
                &task_summary,
                if ctx.state.active_task_count > 0 {
                    BadgeTone::Accent
                } else {
                    BadgeTone::Neutral
                },
                "Open Scanner",
                || ctx.events.publish(AppEvent::NavigateToModule(module_ids::SCANNER.into())),
            );
        });

        ui.add_space(16.0);

        // Background task demonstration section
        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Background Task Demonstration")
                            .size(15.0)
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Clear Finished").clicked() {
                            ctx.tasks.clear_finished();
                        }
                        if ui.button("Run Simulated Job (3s)").clicked() {
                            let egui_ctx = ui.ctx().clone();
                            ctx.services.processing.start_demo_job(
                                "Simulated Reconstruction Pass",
                                3000,
                                self.simulate_failure,
                                Some(egui_ctx),
                                ctx.tasks,
                                ctx.events,
                            );
                        }
                        ui.checkbox(&mut self.simulate_failure, "Simulate failure");
                    });
                });

                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Tasks execute on a dedicated Tokio worker pool and report progress asynchronously so sidebar navigation and UI controls remain responsive.",
                    )
                    .size(12.5)
                    .color(ThemeColors::TEXT_SECONDARY),
                );
                ui.add_space(10.0);

                let tasks = ctx.tasks.tasks().to_vec();
                if tasks.is_empty() {
                    ui.label(
                        RichText::new("No background tasks executed in this session yet.")
                            .size(12.5)
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                } else {
                    for task in tasks.iter().rev().take(6) {
                        egui::Frame::new()
                            .fill(ThemeColors::BG_MAIN)
                            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("#{} {}", task.id, task.label)).strong());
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
                                            ui.label(
                                                RichText::new(format_progress_percent(task.progress))
                                                    .small()
                                                    .color(ThemeColors::TEXT_SECONDARY),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                                ui.add(egui::ProgressBar::new(task.progress).desired_height(8.0));
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(&task.message)
                                        .small()
                                        .color(ThemeColors::TEXT_SECONDARY),
                                );
                            });
                        ui.add_space(6.0);
                    }
                }
            });
    }
}

fn summary_card(
    ui: &mut egui::Ui,
    heading: &str,
    value: &str,
    tone: BadgeTone,
    action_label: &str,
    on_click: impl FnOnce(),
) {
    egui::Frame::new()
        .fill(ThemeColors::BG_MAIN)
        .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_height(104.0);
            ui.label(
                RichText::new(heading)
                    .size(12.0)
                    .color(ThemeColors::TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            status_badge(ui, value, tone);
            ui.add_space(12.0);
            if ui.button(action_label).clicked() {
                on_click();
            }
        });
}
