use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::components::viewport_frame::viewport_frame;
use crate::ui::theme::ThemeColors;

pub struct ScannerModule {
    scan_name: String,
    turntable_steps: u32,
    exposure_ms: u32,
}

impl Default for ScannerModule {
    fn default() -> Self {
        Self {
            scan_name: "scan_001".to_string(),
            turntable_steps: 200,
            exposure_ms: 16,
        }
    }
}

impl AppModule for ScannerModule {
    fn id(&self) -> &str {
        module_ids::SCANNER
    }

    fn title(&self) -> &str {
        "Scanner"
    }

    fn icon(&self) -> &str {
        "scanner"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::CoreWorkspace)
    }

    fn description(&self) -> &str {
        "Automated scan acquisition workflow combining turntable motion, laser capture, and calibration."
    }

    fn is_placeholder(&self) -> bool {
        true
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Placeholder
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let hw_connected = ctx.state.hardware_status.is_connected();
        let badge = if hw_connected {
            ("Hardware Ready", BadgeTone::Success)
        } else {
            ("Offline Mode", BadgeTone::Warning)
        };

        panel_header(ui, self.title(), self.description(), Some(badge));

        ui.columns(2, |cols| {
            egui::Frame::new()
                .fill(ThemeColors::BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(14))
                .show(&mut cols[0], |ui| {
                    ui.label(RichText::new("Scan Parameters").strong());
                    ui.add_space(8.0);
                    egui::Grid::new("scanner_params_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Scan ID:");
                            ui.text_edit_singleline(&mut self.scan_name);
                            ui.end_row();

                            ui.label("Turntable Steps:");
                            ui.add(egui::DragValue::new(&mut self.turntable_steps).range(16..=3200));
                            ui.end_row();

                            ui.label("Exposure (ms):");
                            ui.add(egui::DragValue::new(&mut self.exposure_ms).range(1..=500));
                            ui.end_row();
                        });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let start_btn = ui.add_enabled(
                            hw_connected,
                            egui::Button::new("Start Hardware Scan"),
                        );
                        if !hw_connected {
                            start_btn.on_disabled_hover_text(
                                "Connect a scanner controller in Hardware Manager first.",
                            );
                        }

                        if ui.button("Run Simulated Task").clicked() {
                            let egui_ctx = ui.ctx().clone();
                            let scan_id = self.scan_name.clone();
                            ctx.events.publish(AppEvent::ScanStarted {
                                scan_id: scan_id.clone(),
                            });
                            ctx.tasks.spawn_simulated_task(
                                format!("Simulated Scan ({scan_id})"),
                                2500,
                                false,
                                Some(egui_ctx),
                                ctx.events,
                            );
                        }
                    });
                });

            viewport_frame(
                &mut cols[1],
                280.0,
                |ui| {
                    ui.label(
                        RichText::new("Acquisition Preview")
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    );
                },
                "No Active Scan Stream",
                "Connect camera and laser controller to preview live acquisition.",
            );
        });
    }
}
