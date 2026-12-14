use crate::core::app_state::AppState;
use crate::core::events::{AppEvent, EventBus};
use crate::core::navigation::ModuleSection;
use crate::core::task_manager::TaskManager;
use crate::subsystems::Subsystems;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ModuleStatus {
    Idle,
    Active,
    Foundation,
    Busy(String),
    Warning(String),
    Error(String),
}

impl ModuleStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Idle".to_string(),
            Self::Active => "Active".to_string(),
            Self::Foundation => "Milestone 1 Shell".to_string(),
            Self::Busy(msg) => format!("Busy: {msg}"),
            Self::Warning(msg) => format!("Warning: {msg}"),
            Self::Error(msg) => format!("Error: {msg}"),
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ModuleDescriptor {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub section: ModuleSection,
    pub description: String,
    pub version: String,
    pub status: ModuleStatus,
}

/// Shared execution context passed to modules for main canvas, inspector, and event callbacks.
pub struct ModuleContext<'a> {
    pub state: &'a mut AppState,
    pub events: &'a mut EventBus,
    pub tasks: &'a mut TaskManager,
    pub subsystems: &'a mut Subsystems,
    pub render_state: Option<&'a eframe::egui_wgpu::RenderState>,
}

/// Unified interface implemented by every studio module.
pub trait AppModule {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn icon(&self) -> &str;
    fn section(&self) -> ModuleSection;
    fn description(&self) -> &str;

    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }

    fn status(&self) -> ModuleStatus {
        ModuleStatus::Foundation
    }

    fn descriptor(&self) -> ModuleDescriptor {
        ModuleDescriptor {
            id: self.id().to_string(),
            title: self.title().to_string(),
            icon: self.icon().to_string(),
            section: self.section(),
            description: self.description().to_string(),
            version: self.version().to_string(),
            status: self.status(),
        }
    }

    fn on_activate(&mut self, _ctx: &mut ModuleContext<'_>) {}

    fn on_event(&mut self, _event: &AppEvent, _ctx: &mut ModuleContext<'_>) {}

    /// Main workspace canvas rendering.
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>);

    /// Context-sensitive right inspector panel rendering.
    fn inspector_ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>);
}
