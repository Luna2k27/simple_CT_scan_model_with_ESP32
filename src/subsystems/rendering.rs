use std::path::Path;

use crate::core::error::AppError;
use crate::subsystems::ply_loader::{load_ply_file, LoadedModel3D};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ModelLayer {
    PointCloud,
    Mesh,
    TexturedMesh,
}

impl ModelLayer {
    pub fn label(self) -> &'static str {
        match self {
            Self::PointCloud => "Point Cloud",
            Self::Mesh => "Mesh",
            Self::TexturedMesh => "Textured Model",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadingMode {
    Solid,
    Wireframe,
    Points,
}

impl ShadingMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Wireframe => "Wireframe",
            Self::Points => "Points",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: [f32; 3],
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.42,
            distance: 3.2,
            target: [0.0, 0.0, 0.0],
        }
    }
}

impl OrbitCamera {
    pub fn fit_model(&mut self, model: &LoadedModel3D) {
        self.target = model.center;
        self.distance = (model.radius * 2.8).max(0.25);
        self.yaw = 0.65;
        self.pitch = 0.40;
    }

    pub fn eye_position(&self) -> [f32; 3] {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        [
            self.target[0] + self.distance * cp * sy,
            self.target[1] + self.distance * sp,
            self.target[2] + self.distance * cp * cy,
        ]
    }

    /// Returns camera basis vectors (right, up, forward) for view projection.
    pub fn basis(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let eye = self.eye_position();
        let fwd = normalize([
            self.target[0] - eye[0],
            self.target[1] - eye[1],
            self.target[2] - eye[2],
        ]);
        let world_up = [0.0, 1.0, 0.0];
        let right = normalize(cross(fwd, world_up));
        let up = cross(right, fwd);
        (right, up, fwd)
    }

    /// Projects a world-space point into viewport coordinates plus view-space depth `z`.
    pub fn project(&self, point: [f32; 3], rect: egui::Rect) -> Option<(egui::Pos2, f32)> {
        let eye = self.eye_position();
        let (right, up, fwd) = self.basis();
        let rel = [point[0] - eye[0], point[1] - eye[1], point[2] - eye[2]];
        let vz = dot(rel, fwd);
        if vz <= 0.01 {
            return None;
        }
        let vx = dot(rel, right);
        let vy = dot(rel, up);
        let focal = rect.height().min(rect.width()) * 0.95;
        let sx = rect.center().x + (vx / vz) * focal;
        let sy = rect.center().y - (vy / vz) * focal;
        Some((egui::Pos2::new(sx, sy), vz))
    }
}

/// 3D rendering subsystem holding loaded geometry, display modes, and interactive orbit camera.
pub struct RenderingSubsystem {
    pub active_layer: ModelLayer,
    pub shading_mode: ShadingMode,
    pub show_grid: bool,
    pub point_size: f32,
    pub camera: OrbitCamera,
    pub loaded_model: Option<LoadedModel3D>,
    pub last_error: Option<String>,
}

impl Default for RenderingSubsystem {
    fn default() -> Self {
        Self {
            active_layer: ModelLayer::Mesh,
            shading_mode: ShadingMode::Solid,
            show_grid: true,
            point_size: 2.5,
            camera: OrbitCamera::default(),
            loaded_model: None,
            last_error: None,
        }
    }
}

impl RenderingSubsystem {
    pub fn load_model_files(
        &mut self,
        name: String,
        point_cloud_path: Option<&Path>,
        mesh_path: Option<&Path>,
    ) -> Result<&LoadedModel3D, AppError> {
        let points = match point_cloud_path {
            Some(p) if p.is_file() => load_ply_file(p)?.0,
            _ => Vec::new(),
        };

        let (mesh_vertices, mesh_triangles) = match mesh_path {
            Some(p) if p.is_file() => load_ply_file(p)?,
            _ => (Vec::new(), Vec::new()),
        };

        if points.is_empty() && mesh_vertices.is_empty() {
            return Err(AppError::MissingModelFile(
                "No readable point cloud or mesh geometry found for this scan.".to_string(),
            ));
        }

        let model = LoadedModel3D::from_parts(
            name,
            point_cloud_path.map(|p| p.display().to_string()),
            mesh_path.map(|p| p.display().to_string()),
            points,
            mesh_vertices,
            mesh_triangles,
        );

        self.camera.fit_model(&model);
        if !model.mesh_triangles.is_empty() {
            self.active_layer = ModelLayer::Mesh;
            self.shading_mode = ShadingMode::Solid;
        } else {
            self.active_layer = ModelLayer::PointCloud;
            self.shading_mode = ShadingMode::Points;
        }
        self.last_error = None;
        self.loaded_model = Some(model);
        Ok(self.loaded_model.as_ref().unwrap())
    }

    pub fn clear_model(&mut self) {
        self.loaded_model = None;
        self.last_error = None;
        self.camera = OrbitCamera::default();
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}
