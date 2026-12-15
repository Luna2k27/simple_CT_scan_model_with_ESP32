use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::events::AppEvent;
use crate::core::module_interface::ModuleContext;
use crate::subsystems::hardware::{TURNTABLE_MAX_SPEED_PCT, TURNTABLE_MIN_SPEED_PCT};
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

/// Reusable UI panel for connecting to a YOLO UNO Grove A3-A2 DC motor controller over Serial
/// and adjusting rotation speed smoothly via a 0–100% PWM slider.
pub fn render_turntable_controls(
    ui: &mut egui::Ui,
    ctx: &mut ModuleContext<'_>,
    id_salt: &str,
) {
    let p = ThemePalette::from_ui(ui);
    let is_connected = ctx.subsystems.hardware.is_connected();
    let connected_name = ctx.subsystems.hardware.connected_port.clone();

    egui::Frame::new()
        .fill(p.bg_sidebar)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            // Header row: title + connection badge + COM port selector
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Turntable Motor Controller (YOLO UNO Grove A3-A2)").strong());

                if let Some(ref port) = connected_name {
                    status_badge(ui, &format!("Connected: {port}"), BadgeTone::Success);
                } else {
                    status_badge(ui, "Disconnected", BadgeTone::Neutral);
                }

                ui.separator();

                let ports = ctx.subsystems.hardware.discovered_ports.clone();
                let selected_text = ctx
                    .subsystems
                    .hardware
                    .selected_port
                    .as_ref()
                    .and_then(|sel| {
                        ports
                            .iter()
                            .find(|p| &p.name == sel)
                            .map(|p| format!("{} ({})", p.name, p.port_type))
                    })
                    .or_else(|| ctx.subsystems.hardware.selected_port.clone())
                    .unwrap_or_else(|| "Select COM port...".to_string());

                egui::ComboBox::from_id_salt(format!("{id_salt}_com_port"))
                    .selected_text(selected_text)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        if ports.is_empty() {
                            ui.label(
                                RichText::new("Click 'Scan Ports' to find USB boards")
                                    .small()
                                    .color(p.text_secondary),
                            );
                        } else {
                            for port in &ports {
                                let label = format!("{} ({})", port.name, port.port_type);
                                ui.selectable_value(
                                    &mut ctx.subsystems.hardware.selected_port,
                                    Some(port.name.clone()),
                                    label,
                                );
                            }
                        }
                    });

                if ui
                    .button("Scan Ports")
                    .on_hover_text("Scan connected USB / COM serial ports (115200 baud)")
                    .clicked()
                {
                    ctx.events.publish(AppEvent::RefreshSerialPortsRequested);
                }

                if is_connected {
                    if ui.button("Disconnect").clicked() {
                        ctx.events.publish(AppEvent::DisconnectTurntableRequested);
                    }
                } else {
                    let selected_port = ctx.subsystems.hardware.selected_port.clone();
                    if ui
                        .add_enabled(selected_port.is_some(), egui::Button::new("Connect"))
                        .on_disabled_hover_text(
                            "Click 'Scan Ports' and select your YOLO UNO COM port.",
                        )
                        .clicked()
                    {
                        if let Some(port) = selected_port {
                            ctx.events
                                .publish(AppEvent::ConnectTurntableRequested { port });
                        }
                    }
                }
            });

            ui.add_space(8.0);

            // Speed slider (0-100% PWM) + Start/Stop & Direction controls
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Rotation Speed:").strong());

                let mut speed_pct = ctx.subsystems.hardware.turntable_speed_pct;
                ui.spacing_mut().slider_width = 220.0;
                let slider_resp = ui.add(
                    egui::Slider::new(&mut speed_pct, TURNTABLE_MIN_SPEED_PCT..=TURNTABLE_MAX_SPEED_PCT)
                        .step_by(1.0)
                        .fixed_decimals(0)
                        .suffix(" %"),
                );
                if slider_resp.changed() {
                    ctx.events.publish(AppEvent::SetTurntableSpeedRequested {
                        speed_pct,
                        force: false,
                    });
                }
                if slider_resp.drag_stopped() || slider_resp.lost_focus() {
                    ctx.events.publish(AppEvent::SetTurntableSpeedRequested {
                        speed_pct,
                        force: true,
                    });
                }

                let pwm_val = if ctx.subsystems.hardware.turntable_running && speed_pct > 0.5 {
                    ((speed_pct * 255.0) / 100.0).round() as u8
                } else {
                    0
                };
                let state_text = if pwm_val > 0 {
                    format!("PWM {pwm_val}/255")
                } else {
                    "Stopped".to_string()
                };
                ui.label(RichText::new(state_text).small().color(p.text_secondary));

                ui.separator();

                let running = ctx.subsystems.hardware.turntable_running;
                let run_btn = egui::Button::new(if running { "Stop" } else { "Start" })
                    .selected(running);
                if ui.add(run_btn).clicked() {
                    ctx.events.publish(AppEvent::SetTurntableRunningRequested {
                        running: !running,
                    });
                }

                let dir = ctx.subsystems.hardware.turntable_direction;
                let dir_lbl = if dir >= 0 {
                    "Dir: CW (A3) ↻"
                } else {
                    "Dir: CCW (A2) ↺"
                };
                if ui
                    .button(dir_lbl)
                    .on_hover_text("Switch PWM output between A3 (CW) and A2 (CCW)")
                    .clicked()
                {
                    ctx.events.publish(AppEvent::SetTurntableDirectionRequested {
                        direction: if dir >= 0 { -1 } else { 1 },
                    });
                }

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Presets:").small().color(p.text_secondary));
                    for preset in [0.0_f32, 25.0, 50.0, 75.0, 100.0] {
                        let active =
                            (ctx.subsystems.hardware.turntable_speed_pct - preset).abs() < 1.5;
                        let lbl = format!("{preset:.0}%");
                        if ui.selectable_label(active, lbl).clicked() {
                            ctx.events.publish(AppEvent::SetTurntableSpeedRequested {
                                speed_pct: preset,
                                force: true,
                            });
                        }
                    }
                });
            });

            if let Some(err) = &ctx.subsystems.hardware.last_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).small().color(p.error));
            } else if let Some(reply) = &ctx.subsystems.hardware.last_response {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("MCU: {reply}"))
                        .monospace()
                        .small()
                        .color(p.text_secondary),
                );
            }
        });
}
