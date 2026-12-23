use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::error::AppError;

pub const DEFAULT_CONFIG_PATH: &str = "config/default.toml";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub app: AppSettings,
    pub logging: LoggingConfig,
    pub python: PythonConfig,
    pub hardware: HardwareConfig,
    pub scanner: ScannerConfig,
    pub paths: PathsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub workspace_name: String,
    pub theme: String,
    pub window_width: f32,
    pub window_height: f32,
    pub sidebar_collapsed: bool,
    pub inspector_open: bool,
    pub default_module: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LoggingConfig {
    pub level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PythonConfig {
    pub venv_dir: String,
    pub python_executable: String,
    pub worker_module: String,
    pub protocol_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HardwareConfig {
    pub default_baud_rate: u32,
    pub auto_refresh_ports: bool,
    pub connection_timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScannerConfig {
    pub rotation_range: f32,
    pub angle_step: f32,
    pub capture_frames: usize,
    pub settle_time_ms: u64,
    pub camera_resolution: [u32; 2],
    pub auto_segmentation: bool,
    pub reconstruction_method: String,
    pub rev_duration_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PathsConfig {
    pub data_dir: String,
    pub scans_dir: String,
    pub pointclouds_dir: String,
    pub models_dir: String,
    pub projects_dir: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            app: AppSettings::default(),
            logging: LoggingConfig::default(),
            python: PythonConfig::default(),
            hardware: HardwareConfig::default(),
            scanner: ScannerConfig::default(),
            paths: PathsConfig::default(),
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            workspace_name: "Default Workspace".to_string(),
            theme: "light".to_string(),
            window_width: 1400.0,
            window_height: 840.0,
            sidebar_collapsed: false,
            inspector_open: true,
            default_module: "workspace".to_string(),
        }
    }
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
        }
    }
}

impl Default for PythonConfig {
    fn default() -> Self {
        Self {
            venv_dir: "python_engine/.venv".to_string(),
            python_executable: String::new(),
            worker_module: "scanner_engine.worker".to_string(),
            protocol_version: "1.0".to_string(),
        }
    }
}

impl Default for HardwareConfig {
    fn default() -> Self {
        Self {
            default_baud_rate: 115200,
            auto_refresh_ports: false,
            connection_timeout_ms: 2000,
        }
    }
}

impl Default for ScannerConfig {
    fn default() -> Self {
        Self {
            rotation_range: 360.0,
            angle_step: 10.0,
            capture_frames: 5,
            settle_time_ms: 500,
            camera_resolution: [1280, 720],
            auto_segmentation: true,
            reconstruction_method: "visual_hull".to_string(),
            rev_duration_ms: 12_000,
        }
    }
}

impl Default for PathsConfig {
    fn default() -> Self {
        Self {
            data_dir: "data".to_string(),
            scans_dir: "data/scans".to_string(),
            pointclouds_dir: "data/pointclouds".to_string(),
            models_dir: "data/models".to_string(),
            projects_dir: "data/projects".to_string(),
        }
    }
}

impl AppConfig {
    pub fn load_from_file(path: &Path) -> Result<Self, AppError> {
        let path_str = path.display().to_string();
        let raw = fs::read_to_string(path).map_err(|source| AppError::ConfigLoad {
            path: path_str.clone(),
            source,
        })?;

        let parsed: Self = toml::from_str(&raw).map_err(|source| AppError::ConfigParse {
            path: path_str,
            source,
        })?;

        Ok(parsed)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), AppError> {
        let path_str = path.display().to_string();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| AppError::ConfigSave {
                path: path_str.clone(),
                source,
            })?;
        }
        let serialized = toml::to_string_pretty(self)
            .map_err(|err| AppError::StorageError(format!("Failed to serialize config: {err}")))?;
        fs::write(path, serialized).map_err(|source| AppError::ConfigSave {
            path: path_str,
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_toml_config() {
        let toml_src = r#"
[app]
workspace_name = "Photogrammetry Bench"
theme = "dark"
window_width = 1600.0
window_height = 900.0
sidebar_collapsed = true
inspector_open = false
default_module = "scanner"

[python]
venv_dir = "python_engine/.venv"
protocol_version = "1.0"
"#;
        let cfg: AppConfig = toml::from_str(toml_src).expect("valid TOML should parse");
        assert_eq!(cfg.app.workspace_name, "Photogrammetry Bench");
        assert_eq!(cfg.app.theme, "dark");
        assert!(cfg.app.sidebar_collapsed);
        assert!(!cfg.app.inspector_open);
        assert_eq!(cfg.python.protocol_version, "1.0");
    }

    #[test]
    fn rejects_invalid_toml_file() {
        let tmp = std::env::temp_dir().join("scanner_studio_invalid_test.toml");
        fs::write(&tmp, "not valid = [toml").expect("write temp file");
        let res = AppConfig::load_from_file(&tmp);
        let _ = fs::remove_file(&tmp);
        assert!(matches!(res, Err(AppError::ConfigParse { .. })));
    }
}
