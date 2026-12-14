use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::config::PathsConfig;
use crate::core::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct ProjectManifest {
    pub name: String,
    pub version: String,
    pub created_utc: String,
    pub scans: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DirectorySummary {
    pub label: &'static str,
    pub path: PathBuf,
    pub exists: bool,
    pub item_count: usize,
}

/// Manages `3DScannerProject` layout and workspace storage directories.
#[derive(Debug, Default)]
pub struct StorageSubsystem;

impl StorageSubsystem {
    pub fn new() -> Self {
        Self
    }

    pub fn ensure_directories(&self, paths: &PathsConfig) -> Result<(), AppError> {
        for dir in [
            &paths.data_dir,
            &paths.scans_dir,
            &paths.pointclouds_dir,
            &paths.models_dir,
            &paths.projects_dir,
        ] {
            fs::create_dir_all(dir).map_err(|err| {
                AppError::StorageError(format!("Failed to create directory '{dir}': {err}"))
            })?;
        }
        Ok(())
    }

    pub fn inspect_directories(&self, paths: &PathsConfig) -> Vec<DirectorySummary> {
        let entries = [
            ("Scans", &paths.scans_dir),
            ("Point Clouds", &paths.pointclouds_dir),
            ("Models", &paths.models_dir),
            ("Projects", &paths.projects_dir),
        ];

        entries
            .into_iter()
            .map(|(label, raw_path)| {
                let path = PathBuf::from(raw_path);
                let exists = path.exists();
                let item_count = if exists { count_entries(&path) } else { 0 };
                DirectorySummary {
                    label,
                    path,
                    exists,
                    item_count,
                }
            })
            .collect()
    }
}

fn count_entries(path: &Path) -> usize {
    let Ok(read_dir) = fs::read_dir(path) else {
        return 0;
    };
    read_dir
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name() != ".gitkeep")
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_project_manifest() {
        let manifest = ProjectManifest {
            name: "Ceramic Mug".to_string(),
            version: "0.1.0".to_string(),
            created_utc: "2026-12-14T00:00:00Z".to_string(),
            scans: vec!["scan_001".to_string()],
        };
        let raw = serde_json::to_string_pretty(&manifest).expect("serialize project.json");
        let parsed: ProjectManifest = serde_json::from_str(&raw).expect("parse project.json");
        assert_eq!(parsed.name, "Ceramic Mug");
        assert_eq!(parsed.scans, vec!["scan_001"]);
    }
}
