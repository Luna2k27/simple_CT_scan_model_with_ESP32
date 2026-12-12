use thiserror::Error;

/// Centralized application error type with structured causes and user-facing messages.
#[derive(Debug, Error)]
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

    #[error("Hardware unavailable: {0}")]
    HardwareUnavailable(String),

    #[error("Serial port error: {0}")]
    SerialError(String),

    #[error("Module not registered: {0}")]
    ModuleNotFound(String),

    #[error("Background task error: {0}")]
    TaskError(String),

    #[error("Storage error: {0}")]
    StorageError(String),
}

impl AppError {
    /// Returns a concise, user-friendly message suitable for UI banners or status alerts.
    pub fn user_message(&self) -> String {
        match self {
            Self::ConfigLoad { path, .. } => {
                format!("Could not read configuration '{path}'. Using default settings.")
            }
            Self::ConfigParse { path, source } => {
                format!("Configuration '{path}' contains invalid TOML ({source}). Using defaults.")
            }
            Self::ConfigSave { path, .. } => {
                format!("Could not save configuration to '{path}'.")
            }
            Self::HardwareUnavailable(msg) => format!("Hardware unavailable: {msg}"),
            Self::SerialError(msg) => format!("Serial communication error: {msg}"),
            Self::ModuleNotFound(id) => format!("Requested module '{id}' is not registered."),
            Self::TaskError(msg) => format!("Task failed: {msg}"),
            Self::StorageError(msg) => format!("Storage error: {msg}"),
        }
    }
}
