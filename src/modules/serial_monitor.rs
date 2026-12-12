use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::theme::ThemeColors;

#[derive(Default)]
pub struct SerialMonitorModule {
    command_input: String,
    lines: Vec<String>,
    last_error: Option<String>,
}

impl SerialMonitorModule {
    fn push_line(&mut self, line: String) {
        if self.lines.len() >= 400 {
            self.lines.remove(0);
        }
        self.lines.push(line);
    }
}

impl AppModule for SerialMonitorModule {
    fn id(&self) -> &str {
        module_ids::SERIAL_MONITOR
    }

    fn title(&self) -> &str {
        "Serial Monitor"
    }

    fn icon(&self) -> &str {
        "serial"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::Hardware)
    }

    fn description(&self) -> &str {
        "Real-time serial command console for communicating with external scanner microcontrollers."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_event(&mut self, event: &AppEvent, _ctx: &mut ModuleContext<'_>) {
        match event {
            AppEvent::HardwareConnected { port, baud_rate } => {
                self.last_error = None;
                self.push_line(format!("[SYS] Connected to {port} @ {baud_rate} baud"));
            }
            AppEvent::HardwareDisconnected { reason } => {
                let suffix = reason.as_deref().unwrap_or("closed by user");
                self.push_line(format!("[SYS] Disconnected ({suffix})"));
            }
            AppEvent::HardwareError(err) => {
                self.push_line(format!("[ERR] {err}"));
            }
            AppEvent::SerialCommandSent(cmd) => {
                self.push_line(format!("TX > {cmd}"));
            }
            AppEvent::SerialMessageReceived(msg) => {
                self.push_line(format!("RX < {msg}"));
            }
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let connected = ctx.state.hardware_status.is_connected();
        let badge = if connected {
            ("Port Open", BadgeTone::Success)
        } else {
            ("Disconnected", BadgeTone::Neutral)
        };

        panel_header(ui, self.title(), self.description(), Some(badge));

        // Output console area
        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_height(300.0);
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .max_height(340.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if self.lines.is_empty() {
                            ui.label(
                                RichText::new("No serial traffic recorded. Connect a device in Hardware Manager to begin.")
                                    .monospace()
                                    .color(ThemeColors::TEXT_SECONDARY),
                            );
                        } else {
                            for line in &self.lines {
                                ui.label(RichText::new(line).monospace().size(12.0));
                            }
                        }
                    });
            });

        ui.add_space(10.0);

        // Command input row
        ui.horizontal(|ui| {
            let input_resp = ui.add_sized(
                [ui.available_width() - 150.0, 28.0],
                egui::TextEdit::singleline(&mut self.command_input)
                    .hint_text("Enter G-code or controller command..."),
            );

            let send_triggered = (input_resp.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || ui.add_enabled(connected, egui::Button::new("Send")).clicked();

            if send_triggered && !self.command_input.trim().is_empty() {
                let cmd = self.command_input.trim().to_string();
                match ctx.services.hardware.serial.send_line(&cmd) {
                    Ok(_) => {
                        self.last_error = None;
                        self.command_input.clear();
                        ctx.events.publish(AppEvent::SerialCommandSent(cmd));
                    }
                    Err(err) => {
                        self.last_error = Some(err.user_message());
                    }
                }
            }

            if ui.button("Clear").clicked() {
                self.lines.clear();
                self.last_error = None;
            }
        });

        if !connected {
            ui.add_space(4.0);
            ui.label(
                RichText::new("Send is disabled while hardware is disconnected.")
                    .small()
                    .color(ThemeColors::TEXT_SECONDARY),
            );
        }

        if let Some(err) = &self.last_error {
            ui.add_space(4.0);
            ui.label(RichText::new(err).small().color(ThemeColors::ERROR));
        }
    }
}
