use thiserror::Error;

/// Centralized application error type covering configuration, camera, Python engine,
/// reconstruction, project storage, export, and hardware subsystems.
#[derive(Debug, Error)]
#[allow(dead_code)]
pub enum AppError {
    #[error("Failed to read configuration file '{path}': {source}")]
    ConfigLoad {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Invalid TOML configuration in '{path}': {source}")]
    ConfigParse {
        path: String,
        #[source]
        source: toml::de::Error,
    },

    #[error("Failed to write configuration file '{path}': {source}")]
    ConfigSave {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("No camera detected")]
    NoCameraDetected,

    #[error("Camera disconnected: {0}")]
    CameraDisconnected(String),

    #[error("Unsupported camera setting: {0}")]
    UnsupportedCameraSetting(String),

    #[error("Python engine unavailable: {0}")]
    PythonEngineUnavailable(String),

    #[error("Missing Python dependency: {0}")]
    MissingDependency(String),

    #[error("Invalid project: {0}")]
    InvalidProject(String),

    #[error("Missing model file: {0}")]
    MissingModelFile(String),

    #[error("Export failure: {0}")]
    ExportFailure(String),

    #[error("Operation cancelled: {0}")]
    CancelledTask(String),

    #[error("Hardware unavailable: {0}")]
    HardwareUnavailable(String),

    #[error("Serial port error: {0}")]
    SerialError(String),

    #[error("Module not registered: {0}")]
    ModuleNotFound(String),

    #[error("Storage error: {0}")]
    StorageError(String),
}

impl AppError {
    pub fn user_message(&self) -> String {
        match self {
            Self::ConfigLoad { path, .. } => {
                format!("Could not read configuration '{path}'. Using defaults.")
            }
            Self::ConfigParse { path, source } => {
                format!("Invalid TOML in '{path}' ({source}). Using defaults.")
            }
            Self::ConfigSave { path, .. } => {
                format!("Could not save configuration to '{path}'.")
            }
            Self::NoCameraDetected => "No compatible camera detected.".to_string(),
            Self::CameraDisconnected(msg) => format!("Camera disconnected: {msg}"),
            Self::UnsupportedCameraSetting(msg) => format!("Unsupported camera setting: {msg}"),
            Self::PythonEngineUnavailable(msg) => format!("Python engine unavailable: {msg}"),
            Self::MissingDependency(msg) => format!("Missing dependency: {msg}"),
            Self::InvalidProject(msg) => format!("Invalid project: {msg}"),
            Self::MissingModelFile(msg) => format!("Missing model file: {msg}"),
            Self::ExportFailure(msg) => format!("Export failed: {msg}"),
            Self::CancelledTask(msg) => format!("Cancelled: {msg}"),
            Self::HardwareUnavailable(msg) => format!("Hardware unavailable: {msg}"),
            Self::SerialError(msg) => format!("Serial error: {msg}"),
            Self::ModuleNotFound(id) => format!("Module '{id}' is not registered."),
            Self::StorageError(msg) => format!("Storage error: {msg}"),
        }
    }
}
