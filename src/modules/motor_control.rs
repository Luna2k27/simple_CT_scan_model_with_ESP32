use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::theme::ThemeColors;

pub struct MotorControlModule {
    step_angle_deg: f32,
    feed_rate_rpm: f32,
}

impl Default for MotorControlModule {
    fn default() -> Self {
        Self {
            step_angle_deg: 1.8,
            feed_rate_rpm: 15.0,
        }
    }
}

impl AppModule for MotorControlModule {
    fn id(&self) -> &str {
        module_ids::MOTOR_CONTROL
    }

    fn title(&self) -> &str {
        "Motor Control"
    }

    fn icon(&self) -> &str {
        "motor"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::Hardware)
    }

    fn description(&self) -> &str {
        "Manual turntable jogging, homing, and stepper axis motion controls."
    }

    fn is_placeholder(&self) -> bool {
        true
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Placeholder
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let connected = ctx.state.hardware_status.is_connected();
        let badge = if connected {
            ("Controller Connected", BadgeTone::Success)
        } else {
            ("Hardware Disconnected", BadgeTone::Warning)
        };

        panel_header(ui, self.title(), self.description(), Some(badge));

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Turntable Motion Parameters").strong());
                ui.add_space(8.0);

                egui::Grid::new("motor_control_grid")
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Step Increment (deg):");
                        ui.add(egui::DragValue::new(&mut self.step_angle_deg).speed(0.1).range(0.1..=90.0));
                        ui.end_row();

                        ui.label("Target Speed (RPM):");
                        ui.add(egui::DragValue::new(&mut self.feed_rate_rpm).speed(0.5).range(1.0..=120.0));
                        ui.end_row();
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add_enabled(connected, egui::Button::new("Home Axis"));
                    ui.add_enabled(connected, egui::Button::new("Step CCW"));
                    ui.add_enabled(connected, egui::Button::new("Step CW"));
                    ui.add_enabled(connected, egui::Button::new("Disable Steppers"));
                });

                if !connected {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Motion commands require an active controller connection in Hardware Manager.")
                            .small()
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                }
            });
    }
}
