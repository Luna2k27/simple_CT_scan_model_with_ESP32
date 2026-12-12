use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::components::viewport_frame::viewport_frame;
use crate::ui::theme::ThemeColors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliceAxis {
    X,
    Y,
    Z,
}

pub struct SlicerModule {
    axis: SliceAxis,
    position_mm: f32,
}

impl Default for SlicerModule {
    fn default() -> Self {
        Self {
            axis: SliceAxis::Z,
            position_mm: 0.0,
        }
    }
}

impl AppModule for SlicerModule {
    fn id(&self) -> &str {
        module_ids::SLICE_STUDIO
    }

    fn title(&self) -> &str {
        "Slice Studio"
    }

    fn icon(&self) -> &str {
        "slicer"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::CoreWorkspace)
    }

    fn description(&self) -> &str {
        "Geometric cross-section inspection and planar profile extraction."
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

        let has_data = ctx.state.current_project.loaded_mesh.is_some()
            || ctx.state.current_project.loaded_point_cloud.is_some();

        egui::Frame::new()
            .fill(ThemeColors::BG_SIDEBAR)
            .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Slice Plane:").strong());
                    ui.selectable_value(&mut self.axis, SliceAxis::X, "X");
                    ui.selectable_value(&mut self.axis, SliceAxis::Y, "Y");
                    ui.selectable_value(&mut self.axis, SliceAxis::Z, "Z");

                    ui.separator();
                    ui.label("Position (mm):");
                    let slider = ui.add_enabled(
                        has_data,
                        egui::Slider::new(&mut self.position_mm, -100.0..=100.0),
                    );
                    if slider.changed() {
                        ctx.events.publish(AppEvent::SlicePositionChanged {
                            position_mm: self.position_mm,
                        });
                    }
                    if !has_data {
                        ui.label(
                            RichText::new("(Disabled until 3D data is loaded)")
                                .small()
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                    }
                });
            });

        ui.add_space(12.0);

        viewport_frame(
            ui,
            360.0,
            |ui| {
                ui.add_enabled(false, egui::Button::new("Fit View"));
                ui.add_enabled(false, egui::Button::new("Export Contour"));
            },
            "No cross-section data available.",
            "Load a 3D mesh or point cloud to enable planar slicing and 2D contour rendering.",
        );
    }
}
