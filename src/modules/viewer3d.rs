use egui::RichText;

use crate::core::events::AppEvent;
use crate::core::module_interface::{AppModule, ModuleContext, ModuleStatus};
use crate::core::navigation::{module_ids, ModuleCategory};
use crate::ui::components::panel_header::panel_header;
use crate::ui::components::status_badge::BadgeTone;
use crate::ui::components::viewport_frame::viewport_frame;
use crate::ui::theme::ThemeColors;

pub struct Viewer3DModule {
    show_grid: bool,
    render_mode: RenderMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenderMode {
    Points,
    Wireframe,
    Shaded,
}

impl Default for Viewer3DModule {
    fn default() -> Self {
        Self {
            show_grid: true,
            render_mode: RenderMode::Points,
        }
    }
}

impl AppModule for Viewer3DModule {
    fn id(&self) -> &str {
        module_ids::VIEWER_3D
    }

    fn title(&self) -> &str {
        "3D Viewer"
    }

    fn icon(&self) -> &str {
        "viewer3d"
    }

    fn category(&self) -> Option<ModuleCategory> {
        Some(ModuleCategory::CoreWorkspace)
    }

    fn description(&self) -> &str {
        "Interactive 3D point cloud and reconstructed mesh viewport powered by wgpu."
    }

    fn is_placeholder(&self) -> bool {
        true
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Placeholder
    }

    fn on_event(&mut self, event: &AppEvent, _ctx: &mut ModuleContext<'_>) {
        if let AppEvent::PointCloudLoaded { name, .. } = event {
            tracing::info!(module = "viewer3d", point_cloud = %name, "Received PointCloudLoaded event");
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>) {
        let wgpu_badge = if ctx.render_state.is_some() {
            ("wgpu Ready", BadgeTone::Accent)
        } else {
            ("Viewport Placeholder", BadgeTone::Neutral)
        };

        panel_header(ui, self.title(), self.description(), Some(wgpu_badge));

        let loaded_summary = ctx
            .state
            .current_project
            .loaded_mesh
            .as_deref()
            .or(ctx.state.current_project.loaded_point_cloud.as_deref());

        let (title, subtitle) = match loaded_summary {
            Some(name) => (
                name.to_string(),
                "3D rendering pipeline hook ready for wgpu buffer upload.".to_string(),
            ),
            None => (
                "No 3D model loaded.".to_string(),
                "Load a point cloud or mesh from Data Manager, or run a reconstruction pipeline."
                    .to_string(),
            ),
        };

        viewport_frame(
            ui,
            420.0,
            |ui| {
                ui.checkbox(&mut self.show_grid, "Grid");
                ui.separator();
                ui.selectable_value(&mut self.render_mode, RenderMode::Points, "Points");
                ui.selectable_value(&mut self.render_mode, RenderMode::Wireframe, "Wireframe");
                ui.selectable_value(&mut self.render_mode, RenderMode::Shaded, "Shaded");
                ui.separator();
                ui.add_enabled(false, egui::Button::new("Reset Camera"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let backend = if ctx.render_state.is_some() {
                        "Graphics: wgpu"
                    } else {
                        "Graphics: unavailable"
                    };
                    ui.label(
                        RichText::new(backend)
                            .small()
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                });
            },
            &title,
            &subtitle,
        );
    }
}
