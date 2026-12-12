use crate::core::config::AppConfig;
use crate::core::events::NotificationLevel;
use crate::core::navigation::module_ids;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HardwareConnectionStatus {
    Disconnected,
    Connecting { port: String },
    Connected { port: String, baud_rate: u32 },
    Error(String),
}

impl HardwareConnectionStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Disconnected => "Disconnected".to_string(),
            Self::Connecting { port } => format!("Connecting ({port})"),
            Self::Connected { port, baud_rate } => format!("Connected ({port} @ {baud_rate})"),
            Self::Error(err) => format!("Error ({err})"),
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SystemStatus {
    Ready,
    Busy(String),
    Warning(String),
    Error(String),
}

impl SystemStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::Busy(detail) => format!("Busy: {detail}"),
            Self::Warning(detail) => format!("Warning: {detail}"),
            Self::Error(detail) => format!("Error: {detail}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProjectSummary {
    pub name: String,
    pub loaded_point_cloud: Option<String>,
    pub point_count: Option<usize>,
    pub loaded_mesh: Option<String>,
    pub triangle_count: Option<usize>,
}

impl Default for ProjectSummary {
    fn default() -> Self {
        Self {
            name: "Untitled Project".to_string(),
            loaded_point_cloud: None,
            point_count: None,
            loaded_mesh: None,
            triangle_count: None,
        }
    }
}

/// Compact centralized state shared across the shell and status bar.
/// Feature-specific state lives inside each individual module.
#[derive(Debug, Clone)]
pub struct AppState {
    pub active_module_id: String,
    pub hardware_status: HardwareConnectionStatus,
    pub current_project: ProjectSummary,
    pub active_task_count: usize,
    pub active_task_label: Option<String>,
    pub active_task_progress: Option<f32>,
    pub system_status: SystemStatus,
    pub config: AppConfig,
    pub sidebar_collapsed: bool,
    pub banner: Option<(NotificationLevel, String)>,
    pub version: &'static str,
}

impl AppState {
    pub fn from_config(config: AppConfig, startup_warning: Option<String>) -> Self {
        let active_module_id = if config.app.default_module.trim().is_empty() {
            module_ids::OVERVIEW.to_string()
        } else {
            config.app.default_module.clone()
        };
        let sidebar_collapsed = config.app.sidebar_collapsed;
        let (system_status, banner) = match startup_warning {
            Some(msg) => (
                SystemStatus::Warning("Config fallback".to_string()),
                Some((NotificationLevel::Warning, msg)),
            ),
            None => (SystemStatus::Ready, None),
        };

        Self {
            active_module_id,
            hardware_status: HardwareConnectionStatus::Disconnected,
            current_project: ProjectSummary::default(),
            active_task_count: 0,
            active_task_label: None,
            active_task_progress: None,
            system_status,
            config,
            sidebar_collapsed,
            banner,
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    pub fn workspace_name(&self) -> &str {
        &self.config.app.workspace_name
    }
}
