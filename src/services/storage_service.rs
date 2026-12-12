use std::fs;
use std::path::{Path, PathBuf};

use crate::core::config::PathsConfig;
use crate::core::error::AppError;

#[derive(Debug, Clone)]
pub struct DirectorySummary {
    pub label: &'static str,
    pub path: PathBuf,
    pub exists: bool,
    pub item_count: usize,
}

/// Manages local workspace directories for scans, point clouds, meshes, and projects.
#[derive(Debug, Default)]
pub struct StorageService;

impl StorageService {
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
