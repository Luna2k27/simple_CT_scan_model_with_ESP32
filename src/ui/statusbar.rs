use egui::{Frame, Margin, RichText, Stroke};

use crate::core::app_state::{AppState, HardwareConnectionStatus, SystemStatus};
use crate::ui::theme::ThemeColors;
use crate::utils::format_progress_percent;

pub fn render_statusbar(ctx: &egui::Context, state: &AppState) {
    let frame = Frame::new()
        .fill(ThemeColors::BG_SIDEBAR)
        .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
        .inner_margin(Margin::symmetric(12, 5));

    egui::TopBottomPanel::bottom("bottom_status_bar")
        .exact_height(28.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let sys_color = match &state.system_status {
                    SystemStatus::Ready => ThemeColors::SUCCESS,
                    SystemStatus::Busy(_) => ThemeColors::ACCENT,
                    SystemStatus::Warning(_) => ThemeColors::WARNING,
                    SystemStatus::Error(_) => ThemeColors::ERROR,
                };
                ui.colored_label(sys_color, "●");
                ui.label(
                    RichText::new(format!("System: {}", state.system_status.label()))
                        .size(12.0)
                        .color(ThemeColors::TEXT_PRIMARY),
                );

                ui.separator();

                let hw_color = match &state.hardware_status {
                    HardwareConnectionStatus::Connected { .. } => ThemeColors::SUCCESS,
                    HardwareConnectionStatus::Connecting { .. } => ThemeColors::ACCENT,
                    HardwareConnectionStatus::Disconnected => ThemeColors::TEXT_SECONDARY,
                    HardwareConnectionStatus::Error(_) => ThemeColors::ERROR,
                };
                ui.colored_label(hw_color, "●");
                ui.label(
                    RichText::new(format!("Hardware: {}", state.hardware_status.label()))
                        .size(12.0)
                        .color(ThemeColors::TEXT_PRIMARY),
                );

                ui.separator();

                ui.label(
                    RichText::new(format!("Tasks: {}", state.active_task_count))
                        .size(12.0)
                        .color(ThemeColors::TEXT_PRIMARY),
                );

                if let (Some(label), Some(progress)) =
                    (&state.active_task_label, state.active_task_progress)
                {
                    ui.add_space(4.0);
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .desired_width(90.0)
                            .desired_height(12.0),
                    );
                    ui.label(
                        RichText::new(format!("{label} ({})", format_progress_percent(progress)))
                            .size(11.5)
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Version: {}", state.version))
                            .size(12.0)
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                });
            });
        });
}
