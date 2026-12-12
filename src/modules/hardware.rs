use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::app_state::HardwareConnectionStatus;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemeColors;

pub struct HardwareManagerModule {
    selected_port: String,
    baud_rate: u32,
    initial_scan_done: bool,
}

impl Default for HardwareManagerModule {
    fn default() -> Self {
        Self {
            selected_port: String::new(),
            baud_rate: 115200,
            initial_scan_done: false,
        }
    }
}

impl AppModule for HardwareManagerModule {
    fn id(&self) -> &str {
        module_ids::HARDWARE_MANAGER
    }

    fn title(&self) -> &str {
        "Hardware Manager"
    }

    fn icon(&self) -> &str {
        "hardware"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::Hardware)
    }

    fn description(&self) -> &str {
        "Discover serial scanner controllers, inspect device metadata, and manage active connections."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn on_activate(&mut self, ctx: &mut ModuleContext<'_>) {
        self.baud_rate = ctx.state.config.hardware.default_baud_rate;
        if !self.initial_scan_done {
            self.initial_scan_done = true;
            let _ = ctx.services.hardware.refresh_ports();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let (badge_text, badge_tone) = match &ctx.state.hardware_status {
            HardwareConnectionStatus::Connected { .. } => ("Connected", BadgeTone::Success),
            HardwareConnectionStatus::Connecting { .. } => ("Connecting", BadgeTone::Accent),
            HardwareConnectionStatus::Disconnected => ("Disconnected", BadgeTone::Neutral),
            HardwareConnectionStatus::Error(_) => ("Error", BadgeTone::Error),
        };

        panel_header(
            ui,
            self.title(),
            self.description(),
            Some((badge_text, badge_tone)),
        );

        // Connection toolbar
        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Port:").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.selected_port)
                            .desired_width(140.0)
                            .hint_text("e.g. COM3 or /dev/ttyUSB0"),
                    );

                    ui.label(RichText::new("Baud:").strong());
                    egui::ComboBox::from_id_salt("hw_baud_rate")
                        .selected_text(format!("{}", self.baud_rate))
                        .show_ui(ui, |ui| {
                            for rate in [9600, 19200, 38400, 57600, 115200, 250000, 921600] {
                                ui.selectable_value(&mut self.baud_rate, rate, format!("{rate}"));
                            }
                        });

                    if ui.button("Refresh Ports").clicked() {
                        if let Err(err) = ctx.services.hardware.refresh_ports() {
                            tracing::warn!(error = %err, "Serial port refresh failed");
                        }
                    }

                    let is_connected = ctx.state.hardware_status.is_connected();
                    if is_connected {
                        if ui.button("Disconnect").clicked() {
                            ctx.services
                                .hardware
                                .disconnect(None, ctx.events, ctx.state);
                        }
                    } else if ui.button("Connect").clicked() {
                        let timeout_ms = ctx.state.config.hardware.connection_timeout_ms;
                        if let Err(err) = ctx.services.hardware.connect(
                            &self.selected_port,
                            self.baud_rate,
                            timeout_ms,
                            ctx.events,
                            ctx.state,
                        ) {
                            tracing::warn!(error = %err, port = %self.selected_port, "Serial connect failed");
                        }
                    }
                });
            });

        if let Some(err) = &ctx.services.hardware.last_discovery_error {
            ui.add_space(8.0);
            status_badge(ui, err, BadgeTone::Error);
        }

        ui.add_space(14.0);
        ui.label(RichText::new("Detected Serial Devices").strong());
        ui.add_space(6.0);

        let ports = ctx.services.hardware.discovered_ports.clone();
        if ports.is_empty() {
            egui::Frame::new()
                .fill(ThemeColors::BG_MAIN)
                .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("No serial devices detected on this workstation.")
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(
                            "The application remains fully functional offline. Click 'Refresh Ports' after plugging in hardware.",
                        )
                        .small()
                        .color(ThemeColors::TEXT_SECONDARY),
                    );
                });
        } else {
            for port in ports {
                let is_selected = self.selected_port == port.name;
                egui::Frame::new()
                    .fill(if is_selected {
                        ThemeColors::ACCENT_SOFT
                    } else {
                        ThemeColors::BG_MAIN
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_selected {
                            ThemeColors::ACCENT
                        } else {
                            ThemeColors::BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&port.name).monospace().strong());
                            status_badge(ui, &port.port_type, BadgeTone::Neutral);
                            if let Some(prod) = &port.product {
                                ui.label(
                                    RichText::new(prod)
                                        .small()
                                        .color(ThemeColors::TEXT_SECONDARY),
                                );
                            }
                            if let Some(mfg) = &port.manufacturer {
                                ui.label(
                                    RichText::new(format!("by {mfg}"))
                                        .small()
                                        .color(ThemeColors::TEXT_SECONDARY),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Select").clicked() {
                                        self.selected_port = port.name.clone();
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(4.0);
            }
        }
    }
}
