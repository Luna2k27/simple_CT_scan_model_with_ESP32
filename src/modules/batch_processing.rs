use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::core::task_manager::TaskState;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemeColors;
use crate::utils::format_progress_percent;

#[derive(Default)]
pub struct BatchProcessingModule {
    job_duration_ms: u64,
}

impl AppModule for BatchProcessingModule {
    fn id(&self) -> &str {
        module_ids::BATCH_PROCESSING
    }

    fn title(&self) -> &str {
        "Batch Processing"
    }

    fn icon(&self) -> &str {
        "batch"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::AdvancedTools)
    }

    fn description(&self) -> &str {
        "Queue and monitor concurrent background reconstruction and export pipelines."
    }

    fn is_placeholder(&self) -> bool {
        true
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Placeholder
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        if self.job_duration_ms == 0 {
            self.job_duration_ms = 2500;
        }

        panel_header(
            ui,
            self.title(),
            self.description(),
            Some(("Task Runner Ready", BadgeTone::Accent)),
        );

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Simulated Job Duration (ms):");
                    ui.add(
                        egui::DragValue::new(&mut self.job_duration_ms)
                            .speed(100)
                            .range(500..=15000),
                    );
                    if ui.button("Queue Simulated Batch Job").clicked() {
                        let egui_ctx = ui.ctx().clone();
                        ctx.services.processing.start_demo_job(
                            "Batch Point Cloud Filter",
                            self.job_duration_ms,
                            false,
                            Some(egui_ctx),
                            ctx.tasks,
                            ctx.events,
                        );
                    }
                    if ui.button("Clear Finished").clicked() {
                        ctx.tasks.clear_finished();
                    }
                });
            });

        ui.add_space(12.0);
        let tasks = ctx.tasks.tasks().to_vec();
        if tasks.is_empty() {
            ui.label(
                RichText::new("Task queue is empty.")
                    .color(ThemeColors::TEXT_SECONDARY),
            );
        } else {
            for task in tasks.iter().rev() {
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
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                            });
                        });
                        ui.add_space(4.0);
                        ui.add(egui::ProgressBar::new(task.progress).desired_height(6.0));
                    });
                ui.add_space(4.0);
            }
        }
    }
}
