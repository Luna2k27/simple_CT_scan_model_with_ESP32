use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::components::viewport_frame::viewport_frame;
use crate::ui::theme::ThemeColors;

#[derive(Default)]
pub struct CameraModule {
    selected_index: usize,
}

impl AppModule for CameraModule {
    fn id(&self) -> &str {
        module_ids::CAMERA
    }

    fn title(&self) -> &str {
        "Camera"
    }

    fn icon(&self) -> &str {
        "camera"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::ImageProcessing)
    }

    fn description(&self) -> &str {
        "Camera device selection, exposure controls, and live optical calibration feed."
    }

    fn is_placeholder(&self) -> bool {
        true
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Placeholder
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        panel_header(
            ui,
            self.title(),
            self.description(),
            Some(("Placeholder", BadgeTone::Neutral)),
        );

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Camera Device:").strong());

                    let devices = ctx.services.camera.devices();
                    let selected_label = devices
                        .get(self.selected_index)
                        .map(|d| d.name.as_str())
                        .unwrap_or("No camera detected");

                    egui::ComboBox::from_id_salt("camera_device_selector")
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            if devices.is_empty() {
                                ui.label(
                                    RichText::new("No camera backend active")
                                        .color(ThemeColors::TEXT_SECONDARY),
                                );
                            } else {
                                for (idx, dev) in devices.iter().enumerate() {
                                    ui.selectable_value(&mut self.selected_index, idx, &dev.name);
                                }
                            }
                        });

                    if ui.button("Refresh Devices").clicked() {
                        ctx.services.camera.refresh_devices();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let provider_count = ctx.services.camera.providers().len();
                        status_badge(
                            ui,
                            &format!("{provider_count} provider slot"),
                            BadgeTone::Neutral,
                        );
                    });
                });
            });

        ui.add_space(12.0);

        viewport_frame(
            ui,
            300.0,
            |ui| {
                ui.add_enabled(false, egui::Button::new("Start Preview"));
                ui.add_enabled(false, egui::Button::new("Capture Frame"));
            },
            "No Camera Stream Active",
            "Connect a camera provider plugin or UVC backend to preview live frames.",
        );

        ui.add_space(12.0);
        ui.label(RichText::new("Registered Camera Providers").strong());
        ui.add_space(6.0);
        for provider in ctx.services.camera.providers() {
            egui::Frame::new()
                .fill(ThemeColors::BG_MAIN)
                .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(provider.name).strong());
                        ui.label(
                            RichText::new(format!("({})", provider.id))
                                .monospace()
                                .small()
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            status_badge(ui, provider.status, BadgeTone::Neutral);
                        });
                    });
                });
            ui.add_space(4.0);
        }
    }
}
