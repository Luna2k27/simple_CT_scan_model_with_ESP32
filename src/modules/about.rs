use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::subsystems::vision::PROTOCOL_VERSION;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

#[derive(Default)]
pub struct AboutModule;

impl AppModule for AboutModule {
    fn id(&self) -> &str {
        module_ids::ABOUT
    }

    fn title(&self) -> &str {
        "About"
    }

    fn icon(&self) -> &str {
        "about"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::System
    }

    fn description(&self) -> &str {
        "Application version, hybrid Rust + Python architecture, and registered module inventory."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        panel_header(
            ui,
            "3D Scanner Studio",
            self.description(),
            Some((&format!("v{}", ctx.state.version), BadgeTone::Accent)),
        );

        egui::Frame::new()
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Hybrid Architecture").strong());
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "• Primary Application: Rust + egui + eframe + wgpu + Tokio + serde_json + serialport",
                    )
                    .size(12.5)
                    .color(p.text_secondary),
                );
                ui.label(
                    RichText::new(
                        "• Computer Vision Engine: Isolated Python worker (python_engine/.venv) communicating via versioned JSON-Lines IPC",
                    )
                    .size(12.5)
                    .color(p.text_secondary),
                );
                ui.label(
                    RichText::new(format!(
                        "• IPC Protocol Version: v{PROTOCOL_VERSION} | Photogrammetry foundation: COLMAP + OpenCV + Open3D (Milestones 2-4)",
                    ))
                    .size(12.5)
                    .color(p.text_secondary),
                );
            });

        ui.add_space(14.0);
        ui.label(RichText::new("Registered Studio Modules").strong());
        ui.add_space(6.0);

        for desc in &ctx.subsystems.registered_modules {
            egui::Frame::new()
                .fill(p.bg_main)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&desc.title).strong());
                        ui.label(
                            RichText::new(format!("({})", desc.id))
                                .monospace()
                                .small()
                                .color(p.text_secondary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let tone = match desc.status {
                                ModuleStatus::Active => BadgeTone::Success,
                                _ => BadgeTone::Neutral,
                            };
                            status_badge(ui, &desc.status.label(), tone);
                        });
                    });
                    ui.label(
                        RichText::new(&desc.description)
                            .small()
                            .color(p.text_secondary),
                    );
                });
            ui.add_space(4.0);
        }
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        ui.label(RichText::new("Runtime Diagnostics").strong());
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Version: {}", ctx.state.version))
                .small()
                .color(p.text_primary),
        );
        ui.label(
            RichText::new(format!("Camera: {}", ctx.state.camera_status.label()))
                .small()
                .color(p.text_secondary),
        );
        ui.label(
            RichText::new(format!("Python: {}", ctx.state.python_status.label()))
                .small()
                .color(p.text_secondary),
        );
        ui.label(
            RichText::new(format!("Hardware: {}", ctx.state.hardware_status.label()))
                .small()
                .color(p.text_secondary),
        );
    }
}
