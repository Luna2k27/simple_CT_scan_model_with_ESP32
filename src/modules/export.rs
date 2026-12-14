use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::module_interface::{AppModule, ModuleContext};
use crate::core::navigation::{module_ids, ModuleSection};
use crate::subsystems::export::ExportFormat;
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

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let p = ThemePalette::from_ui(ui);
        panel_header(
            ui,
            self.title(),
            self.description(),
            Some(("Milestone 6 Target", BadgeTone::Neutral)),
        );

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
                let has_model = ctx.state.current_project.loaded_model.is_some();
                ui.add_enabled(has_model, egui::Button::new("Export Model"))
                    .on_disabled_hover_text(
                        "Generate or load a 3D model first (Milestone 4-6).",
                    );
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
