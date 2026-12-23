use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ReconstructionStage {
    ImageValidation,
    FeatureExtraction,
    FeatureMatching,
    StructureFromMotion,
    MultiViewStereo,
    PointCloudProcessing,
    MeshReconstruction,
    TextureProcessing,
}

impl ReconstructionStage {
    pub const ALL: [Self; 8] = [
        Self::ImageValidation,
        Self::FeatureExtraction,
        Self::FeatureMatching,
        Self::StructureFromMotion,
        Self::MultiViewStereo,
        Self::PointCloudProcessing,
        Self::MeshReconstruction,
        Self::TextureProcessing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ImageValidation => "1. Image Validation",
            Self::FeatureExtraction => "2. Feature Extraction",
            Self::FeatureMatching => "3. Feature Matching",
            Self::StructureFromMotion => "4. Structure from Motion (COLMAP)",
            Self::MultiViewStereo => "5. Multi-View Stereo",
            Self::PointCloudProcessing => "6. Point Cloud Processing (Open3D)",
            Self::MeshReconstruction => "7. Mesh Reconstruction",
            Self::TextureProcessing => "8. Texture Processing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconstructionPipeline {
    VisualHull,
    StandardColmap,
    MulticolorPolyhedron,
}

impl ReconstructionPipeline {
    pub const ALL: [Self; 3] = [
        Self::VisualHull,
        Self::StandardColmap,
        Self::MulticolorPolyhedron,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::VisualHull => "Visual Hull Silhouette 3D (Turntable)",
            Self::StandardColmap => "Standard Photogrammetry (COLMAP + Open3D)",
            Self::MulticolorPolyhedron => "Multicolored Polyhedron (Color-Face 3D)",
        }
    }

    pub fn protocol_name(self) -> &'static str {
        match self {
            Self::VisualHull => "visual_hull",
            Self::StandardColmap => "standard",
            Self::MulticolorPolyhedron => "polyhedron",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshMethod {
    Poisson,
    BallPivoting,
}

impl MeshMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::Poisson => "Poisson Surface Reconstruction",
            Self::BallPivoting => "Ball Pivoting",
        }
    }

    pub fn protocol_name(self) -> &'static str {
        match self {
            Self::Poisson => "poisson",
            Self::BallPivoting => "ball_pivoting",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct ReconstructionReport {
    pub scan_id: String,
    pub mesh_method: String,
    #[serde(default)]
    pub used_target_masks: bool,
    pub total_images: usize,
    pub registered_images: usize,
    pub point_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub point_cloud_path: Option<String>,
    pub mesh_path: Option<String>,
    pub mesh_obj_path: Option<String>,
    pub elapsed_seconds: f64,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SavedScanSummary {
    pub scan_id: String,
    pub scan_dir: PathBuf,
    pub image_count: usize,
    pub point_cloud_path: Option<PathBuf>,
    pub mesh_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ReconstructionRunState {
    Idle,
    Running {
        scan_id: String,
        stage_index: usize,
        stage_name: String,
        message: String,
        progress: Option<f32>,
        registered_images: Option<usize>,
        total_images: Option<usize>,
    },
    Completed(ReconstructionReport),
    Failed(String),
}

/// Photogrammetry reconstruction pipeline state, saved scan discovery, and options.
pub struct ReconstructionSubsystem {
    pub pipeline: ReconstructionPipeline,
    pub mesh_method: MeshMethod,
    pub use_target_masks: bool,
    pub state: ReconstructionRunState,
    pub last_report: Option<ReconstructionReport>,
    pub saved_scans: Vec<SavedScanSummary>,
    pub selected_scan_id: Option<String>,
}

impl Default for ReconstructionSubsystem {
    fn default() -> Self {
        Self {
            pipeline: ReconstructionPipeline::StandardColmap,
            mesh_method: MeshMethod::Poisson,
            use_target_masks: true,
            state: ReconstructionRunState::Idle,
            last_report: None,
            saved_scans: Vec::new(),
            selected_scan_id: None,
        }
    }
}

impl ReconstructionSubsystem {
    pub fn is_running(&self) -> bool {
        matches!(self.state, ReconstructionRunState::Running { .. })
    }

    pub fn refresh_saved_scans(&mut self, scans_root: &Path) {
        let mut found = Vec::new();
        if let Ok(entries) = fs::read_dir(scans_root) {
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                let Some(scan_id) = dir.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()) else {
                    continue;
                };
                let images_dir = dir.join("images");
                let image_count = fs::read_dir(&images_dir)
                    .map(|rd| {
                        rd.flatten()
                            .filter(|e| {
                                e.path()
                                    .extension()
                                    .and_then(|x| x.to_str())
                                    .is_some_and(|ext| {
                                        matches!(
                                            ext.to_ascii_lowercase().as_str(),
                                            "jpg" | "jpeg" | "png" | "bmp"
                                        )
                                    })
                            })
                            .count()
                    })
                    .unwrap_or(0);

                let pc = {
                    let p1 = dir.join("pointcloud").join("cloud_clean.ply");
                    let p2 = dir.join("reconstruction").join("point_cloud.ply");
                    if p1.is_file() {
                        Some(p1)
                    } else if p2.is_file() {
                        Some(p2)
                    } else {
                        None
                    }
                };
                let mesh = dir.join("mesh").join("model.ply");
                found.push(SavedScanSummary {
                    scan_id,
                    scan_dir: dir,
                    image_count,
                    point_cloud_path: pc,
                    mesh_path: mesh.is_file().then_some(mesh),
                });
            }
        }
        found.sort_by(|a, b| b.scan_id.cmp(&a.scan_id));

        let keep = self
            .selected_scan_id
            .as_ref()
            .is_some_and(|id| found.iter().any(|s| &s.scan_id == id));
        if !keep {
            self.selected_scan_id = found
                .iter()
                .find(|s| s.image_count >= 3 || s.point_cloud_path.is_some())
                .or_else(|| found.first())
                .map(|s| s.scan_id.clone());
        }
        self.saved_scans = found;
    }

    pub fn selected_scan(&self) -> Option<&SavedScanSummary> {
        let id = self.selected_scan_id.as_deref()?;
        self.saved_scans.iter().find(|s| s.scan_id == id)
    }
}
