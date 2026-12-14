use std::collections::VecDeque;
use std::path::PathBuf;

use crate::core::config::AppConfig;
use crate::core::events::NotificationLevel;
use crate::core::navigation::module_ids;

const MAX_RECENT_LOGS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn from_str_lossy(value: &str) -> Self {
        if value.eq_ignore_ascii_case("dark") {
            Self::Dark
        } else {
            Self::Light
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub enum OperationProgress {
    Idle,
    Indeterminate,
    Determinate(f32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum CameraConnectionStatus {
    Disconnected,
    Connecting { device_name: String },
    Connected { device_name: String },
    Error(String),
}

impl CameraConnectionStatus {
    #[allow(dead_code)]
    pub fn label(&self) -> String {
        match self {
            Self::Disconnected => "Disconnected".to_string(),
            Self::Connecting { device_name } => format!("Connecting ({device_name})"),
            Self::Connected { device_name } => format!("Connected ({device_name})"),
            Self::Error(err) => format!("Error ({err})"),
        }
    }

    #[allow(dead_code)]
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PythonEngineStatus {
    Stopped,
    Starting,
    Ready {
        python_version: String,
        protocol_version: String,
    },
    Error(String),
}

impl PythonEngineStatus {
    #[allow(dead_code)]
    pub fn label(&self) -> String {
        match self {
            Self::Stopped => "Stopped".to_string(),
            Self::Starting => "Starting...".to_string(),
            Self::Ready {
                python_version,
                protocol_version,
            } => format!("Ready (Py {python_version}, v{protocol_version})"),
            Self::Error(err) => format!("Error ({err})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum HardwareConnectionStatus {
    Disconnected,
    Connecting { port: String },
    Connected { port: String, baud_rate: u32 },
    Error(String),
}

impl HardwareConnectionStatus {
    #[allow(dead_code)]
    pub fn label(&self) -> String {
        match self {
            Self::Disconnected => "Disconnected".to_string(),
            Self::Connecting { port } => format!("Connecting ({port})"),
            Self::Connected { port, baud_rate } => format!("Connected ({port} @ {baud_rate})"),
            Self::Error(err) => format!("Error ({err})"),
        }
    }

    #[allow(dead_code)]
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
    #[allow(dead_code)]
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
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub scan_count: usize,
    pub loaded_model: Option<String>,
}

impl Default for ProjectSummary {
    fn default() -> Self {
        Self {
            name: "Untitled Project".to_string(),
            path: None,
            dirty: false,
            scan_count: 0,
            loaded_model: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecentLogEntry {
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAction {
    ClearCurrentModel,
    ResetSettingsDraft,
    CancelScanSession,
}

#[derive(Debug, Clone)]
pub struct ConfirmDialogState {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
}

/// Compact centralized state shared by the shell, topbar, inspector, and bottom status panel.
#[derive(Debug, Clone)]
pub struct AppState {
    pub active_module_id: String,
    pub theme: ThemeMode,
    pub system_status: SystemStatus,
    pub current_operation: String,
    pub operation_progress: OperationProgress,
    pub active_task_count: usize,
    pub camera_status: CameraConnectionStatus,
    pub python_status: PythonEngineStatus,
    pub hardware_status: HardwareConnectionStatus,
    pub current_project: ProjectSummary,
    pub config: AppConfig,
    pub sidebar_collapsed: bool,
    pub inspector_open: bool,
    pub logs_drawer_open: bool,
    pub recent_logs: VecDeque<RecentLogEntry>,
    pub last_error: Option<String>,
    pub banner: Option<(NotificationLevel, String)>,
    pub confirm_dialog: Option<ConfirmDialogState>,
    pub version: &'static str,
}

impl AppState {
    pub fn from_config(config: AppConfig, startup_warning: Option<String>) -> Self {
        let active_module_id = if config.app.default_module.trim().is_empty() {
            module_ids::WORKSPACE.to_string()
        } else {
            config.app.default_module.clone()
        };
        let theme = ThemeMode::from_str_lossy(&config.app.theme);
        let sidebar_collapsed = config.app.sidebar_collapsed;
        let inspector_open = config.app.inspector_open;

        let (system_status, banner, last_error) = match startup_warning {
            Some(msg) => (
                SystemStatus::Warning("Config fallback".to_string()),
                Some((NotificationLevel::Warning, msg.clone())),
                Some(msg),
            ),
            None => (SystemStatus::Ready, None, None),
        };

        let mut state = Self {
            active_module_id,
            theme,
            system_status,
            current_operation: "Idle".to_string(),
            operation_progress: OperationProgress::Idle,
            active_task_count: 0,
            camera_status: CameraConnectionStatus::Disconnected,
            python_status: PythonEngineStatus::Stopped,
            hardware_status: HardwareConnectionStatus::Disconnected,
            current_project: ProjectSummary::default(),
            config,
            sidebar_collapsed,
            inspector_open,
            logs_drawer_open: false,
            recent_logs: VecDeque::with_capacity(MAX_RECENT_LOGS),
            last_error,
            banner,
            confirm_dialog: None,
            version: env!("CARGO_PKG_VERSION"),
        };

        state.push_log("INFO", "Shell", "3D Scanner Studio Milestone 1 initialized");
        state
    }

    pub fn push_log(&mut self, level: &str, source: &str, message: impl Into<String>) {
        if self.recent_logs.len() >= MAX_RECENT_LOGS {
            self.recent_logs.pop_front();
        }
        let msg = message.into();
        if level == "ERROR" {
            self.last_error = Some(msg.clone());
        }
        self.recent_logs.push_back(RecentLogEntry {
            level: level.to_string(),
            source: source.to_string(),
            message: msg,
        });
    }
}
