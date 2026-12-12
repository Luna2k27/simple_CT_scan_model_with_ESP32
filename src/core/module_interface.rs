use crate::core::app_state::AppState;
use crate::core::events::{AppEvent, EventBus};
use crate::core::navigation::ModuleCategory;
use crate::core::task_manager::TaskManager;
use crate::services::Services;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ModuleStatus {
    Idle,
    Active,
    Placeholder,
    Busy(String),
    Warning(String),
    Error(String),
}

impl ModuleStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Idle".to_string(),
            Self::Active => "Active".to_string(),
            Self::Placeholder => "Placeholder".to_string(),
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
    pub category: Option<ModuleCategory>,
    pub description: String,
    pub version: String,
    pub is_placeholder: bool,
    pub status: ModuleStatus,
}

/// Shared execution context provided to modules during rendering and event handling.
pub struct ModuleContext<'a> {
    pub state: &'a mut AppState,
    pub events: &'a mut EventBus,
    pub tasks: &'a mut TaskManager,
    pub services: &'a mut Services,
    pub render_state: Option<&'a eframe::egui_wgpu::RenderState>,
}

/// Unified interface implemented by every built-in module and future plugin module.
pub trait AppModule {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn icon(&self) -> &str;
    fn category(&self) -> Option<ModuleCategory>;
    fn description(&self) -> &str;

    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }

    fn is_placeholder(&self) -> bool {
        false
    }

    fn status(&self) -> ModuleStatus {
        if self.is_placeholder() {
            ModuleStatus::Placeholder
        } else {
            ModuleStatus::Idle
        }
    }

    fn descriptor(&self) -> ModuleDescriptor {
        ModuleDescriptor {
            id: self.id().to_string(),
            title: self.title().to_string(),
            icon: self.icon().to_string(),
            category: self.category(),
            description: self.description().to_string(),
            version: self.version().to_string(),
            is_placeholder: self.is_placeholder(),
            status: self.status(),
        }
    }

    fn on_activate(&mut self, _ctx: &mut ModuleContext<'_>) {}

    fn on_event(&mut self, _event: &AppEvent, _ctx: &mut ModuleContext<'_>) {}

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ModuleContext<'_>);
}
