use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::app_state::PythonEngineStatus;
use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::subsystems::export::ExportFormat;
use crate::ui::components::error_state::error_state;
use crate::ui::components::loading_state::loading_state;
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::{status_badge, BadgeTone};
use crate::ui::theme::ThemePalette;

#[derive(Default)]
pub struct ExportModule;

impl AppModule for ExportModule {
    fn id(&self) -> &str {
        module_ids::EXPORT
    }

    fn title(&self) -> &str {
        "Export"
    }

    fn icon(&self) -> &str {
        "export"
    }

    fn section(&self) -> ModuleSection {
        ModuleSection::Primary
    }

    fn description(&self) -> &str {
        "Export reconstructed point clouds and meshes to PLY, OBJ, STL, GLB, or GLTF."
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Active
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        let badge = if ctx.subsystems.export.in_progress {
            ("Exporting...", BadgeTone::Accent)
        } else if ctx.subsystems.rendering.loaded_model.is_some() {
            ("Model Ready", BadgeTone::Success)
        } else {
            ("No Model Loaded", BadgeTone::Neutral)
        };
        panel_header(ui, self.title(), self.description(), Some(badge));

        egui::Frame::new()
            .fill(p.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Export Target").strong());
                ui.add_space(8.0);
                egui::Grid::new("export_form_grid")
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Format:");
                        egui::ComboBox::from_id_salt("export_format_combo")
                            .selected_text(ctx.subsystems.export.selected_format.label())
                            .show_ui(ui, |ui| {
                                for fmt in ExportFormat::ALL {
                                    ui.selectable_value(
                                        &mut ctx.subsystems.export.selected_format,
                                        fmt,
                                        fmt.label(),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("Filename:");
                        ui.text_edit_singleline(&mut ctx.subsystems.export.filename);
                        ui.end_row();

                        ui.label("Output Directory:");
                        ui.text_edit_singleline(&mut ctx.subsystems.export.output_dir);
                        ui.end_row();

                        ui.label("Include Textures:");
                        let tex_ok = ctx.subsystems.export.selected_format.supports_textures();
                        ui.add_enabled(
                            tex_ok,
                            egui::Checkbox::new(&mut ctx.subsystems.export.export_textures, ""),
                        );
                        ui.end_row();
                    });

                ui.add_space(12.0);
                let has_model = ctx.subsystems.rendering.loaded_model.is_some();
                let engine_ready = matches!(ctx.state.python_status, PythonEngineStatus::Ready { .. });
                let can_export = has_model && engine_ready && !ctx.subsystems.export.in_progress;
                if ui
                    .add_enabled(can_export, egui::Button::new("Export Model"))
                    .on_disabled_hover_text(
                        "Reconstruct or load a 3D model in 3D Viewer first and ensure Python engine is ready.",
                    )
                    .clicked()
                {
                    ctx.events.publish(AppEvent::ExportModelRequested);
                }

                if ctx.subsystems.export.in_progress {
                    ui.add_space(8.0);
                    loading_state(ui, "Exporting and validating 3D model on disk...", None);
                }
                if let Some(err) = &ctx.subsystems.export.last_error {
                    ui.add_space(8.0);
                    error_state(ui, "Export Failed", err);
                }
                if let Some(path) = &ctx.subsystems.export.last_exported_path {
                    ui.add_space(8.0);
                    let bytes = ctx.subsystems.export.last_exported_bytes.unwrap_or(0);
                    ui.label(
                        RichText::new(format!("Last export verified: {path} ({bytes} bytes)"))
                            .small()
                            .color(p.success),
                    );
                }
            });
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        let fmt = ctx.subsystems.export.selected_format;
        ui.label(RichText::new("Format Capabilities").strong());
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Extension: .{}", fmt.extension()))
                .small()
                .color(p.text_primary),
        );
        ui.add_space(4.0);
        status_badge(
            ui,
            if fmt.supports_textures() {
                "Textures Supported"
            } else {
                "No Textures"
            },
            if fmt.supports_textures() {
                BadgeTone::Success
            } else {
                BadgeTone::Neutral
            },
        );
        ui.add_space(4.0);
        status_badge(
            ui,
            if fmt.supports_point_cloud() {
                "Point Cloud + Mesh"
            } else {
                "Mesh Only"
            },
            BadgeTone::Neutral,
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new("Outputs are validated on disk before reporting export success.")
                .small()
                .color(p.text_secondary),
        );
    }
}
