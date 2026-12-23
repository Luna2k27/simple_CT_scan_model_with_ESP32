use std::path::Path;

use crate::core::error::AppError;
use crate::subsystems::ply_loader::{load_ply_file, LoadedModel3D, Point3D};

/// Primary viewport inspection mode supporting 3D surface, cross-section slice, and point cloud views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Mesh3D,
    Slice,
    Points,
}

impl ViewMode {
    pub const ALL: [Self; 3] = [Self::Mesh3D, Self::Slice, Self::Points];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mesh3D => "3D",
            Self::Slice => "Slice",
            Self::Points => "Points",
        }
    }
}

/// Cutting-plane normal axis for cross-section inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceAxis {
    X,
    Y,
    Z,
}

impl SliceAxis {
    #[allow(dead_code)]
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X Axis (YZ Plane)",
            Self::Y => "Y Axis (XZ Plane)",
            Self::Z => "Z Axis (XY Plane)",
        }
    }

    /// Returns `(u_axis_index, v_axis_index, u_label, v_label)` for the 2D slice plane.
    pub fn orthogonal_axes(self) -> (usize, usize, &'static str, &'static str) {
        match self {
            Self::X => (2, 1, "Z", "Y"),
            Self::Y => (0, 2, "X", "Z"),
            Self::Z => (0, 1, "X", "Y"),
        }
    }
}

/// Orientation mode for multi-slice tomographic simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlicePlaneMode {
    /// Parallel stack of slices along a single normal axis (X, Y, or Z).
    Parallel(SliceAxis),
    /// Simultaneous orthogonal tri-planar cross-sections (Sagittal X + Axial Y + Coronal Z).
    OrthogonalXyz,
}

impl SlicePlaneMode {
    pub const ALL: [Self; 4] = [
        Self::Parallel(SliceAxis::X),
        Self::Parallel(SliceAxis::Y),
        Self::Parallel(SliceAxis::Z),
        Self::OrthogonalXyz,
    ];

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Parallel(axis) => axis.short_label(),
            Self::OrthogonalXyz => "XYZ",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Parallel(axis) => axis.label(),
            Self::OrthogonalXyz => "Orthogonal Tri-Planar (X + Y + Z)",
        }
    }
}

/// Viewport presentation layout for multi-slice tomographic views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceLayoutMode {
    /// Split view: interactive 3D slice stack on the left + 2D tomographic grid of all slices on the right.
    SplitGrid,
    /// Interactive 3D slice stack above + horizontal scrollable slice filmstrip below.
    Filmstrip,
    /// Full-canvas 3D slice stack with active-slice 2D inset card.
    Stack3D,
}

impl SliceLayoutMode {
    pub const ALL: [Self; 3] = [Self::SplitGrid, Self::Filmstrip, Self::Stack3D];

    pub fn label(self) -> &'static str {
        match self {
            Self::SplitGrid => "Grid",
            Self::Filmstrip => "Filmstrip",
            Self::Stack3D => "3D Stack",
        }
    }
}

/// User-controlled multi-slice tomographic simulation configuration.
#[derive(Debug, Clone)]
pub struct SliceSettings {
    pub plane_mode: SlicePlaneMode,
    pub layout: SliceLayoutMode,
    /// Number of simultaneous parallel slices (`1..=16`) when `plane_mode` is `Parallel(_)`.
    pub slice_count: usize,
    /// Normalized start position `[0.0, 1.0]` of the slice stack (or single slice position when `slice_count == 1`).
    pub start_norm: f32,
    /// Normalized step spacing `[0.02, 0.50]` between consecutive parallel slices.
    pub spacing_norm: f32,
    /// Independent normalized `[X, Y, Z]` slice positions used in `OrthogonalXyz` mode.
    pub orthogonal_pos_norm: [f32; 3],
    /// Index of the highlighted active slice within the current slice stack.
    pub active_slice_index: usize,
    /// Tomographic plane opacity `[0.15, 1.0]` in the 3D viewport (`1.0` = fully opaque).
    pub slice_opacity: f32,
    /// Normalized slab thickness `[0.005, 0.25]` used for slicing point clouds.
    pub band_thickness: f32,
    /// Show the opaque clipped half of the 3D surface behind the active cutting plane.
    pub show_clipped_body: bool,
    /// Show the 2D orthographic active-slice inset card when in `Stack3D` layout.
    pub show_2d_profile: bool,
}

impl Default for SliceSettings {
    fn default() -> Self {
        Self {
            plane_mode: SlicePlaneMode::Parallel(SliceAxis::Y),
            layout: SliceLayoutMode::SplitGrid,
            slice_count: 6,
            start_norm: 0.15,
            spacing_norm: 0.14,
            orthogonal_pos_norm: [0.5, 0.5, 0.5],
            active_slice_index: 2,
            slice_opacity: 0.88,
            band_thickness: 0.05,
            show_clipped_body: false,
            show_2d_profile: true,
        }
    }
}

impl SliceSettings {
    /// Distributes `slice_count` evenly across `[0.08, 0.92]`.
    pub fn fit_full_range(&mut self) {
        let count = self.slice_count.clamp(1, 16);
        self.slice_count = count;
        if count == 1 {
            self.start_norm = 0.5;
        } else {
            self.start_norm = 0.08;
            self.spacing_norm = 0.84 / (count - 1) as f32;
        }
        self.active_slice_index = count / 2;
    }

    /// Resolves the ordered list of `(SliceAxis, normalized_position)` planes for the current mode.
    pub fn resolved_planes(&self) -> Vec<(SliceAxis, f32)> {
        match self.plane_mode {
            SlicePlaneMode::OrthogonalXyz => vec![
                (SliceAxis::X, self.orthogonal_pos_norm[0].clamp(0.0, 1.0)),
                (SliceAxis::Y, self.orthogonal_pos_norm[1].clamp(0.0, 1.0)),
                (SliceAxis::Z, self.orthogonal_pos_norm[2].clamp(0.0, 1.0)),
            ],
            SlicePlaneMode::Parallel(axis) => {
                let count = self.slice_count.clamp(1, 16);
                let start = self.start_norm.clamp(0.0, 1.0);
                if count == 1 {
                    return vec![(axis, start)];
                }
                let step = self.spacing_norm.clamp(0.01, 1.0);
                let raw_end = start + (count - 1) as f32 * step;
                let effective_step = if raw_end <= 1.0 {
                    step
                } else {
                    let clamped_start = start.min(0.96);
                    (1.0 - clamped_start) / (count - 1) as f32
                };
                let effective_start = if raw_end <= 1.0 {
                    start
                } else {
                    start.min(0.96)
                };
                (0..count)
                    .map(|i| {
                        (
                            axis,
                            (effective_start + i as f32 * effective_step).clamp(0.0, 1.0),
                        )
                    })
                    .collect()
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct SliceSegment3D {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub color: [u8; 3],
}

#[derive(Debug, Clone)]
pub struct TomographicSlice {
    pub index: usize,
    pub label: String,
    pub axis: SliceAxis,
    pub position_norm: f32,
    pub plane_coord: f32,
    pub is_active: bool,
    pub segments: Vec<SliceSegment3D>,
    pub sliced_points: Vec<Point3D>,
    pub profile_extents_2d: Option<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ModelLayer {
    PointCloud,
    Mesh,
    TexturedMesh,
}

#[allow(dead_code)]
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

/// 3D rendering subsystem holding loaded geometry, display modes, slice state, and interactive orbit camera.
pub struct RenderingSubsystem {
    pub view_mode: ViewMode,
    pub active_layer: ModelLayer,
    pub shading_mode: ShadingMode,
    pub slice: SliceSettings,
    pub show_grid: bool,
    pub point_size: f32,
    pub camera: OrbitCamera,
    pub loaded_model: Option<LoadedModel3D>,
    pub last_error: Option<String>,
}

impl Default for RenderingSubsystem {
    fn default() -> Self {
        Self {
            view_mode: ViewMode::Mesh3D,
            active_layer: ModelLayer::Mesh,
            shading_mode: ShadingMode::Solid,
            slice: SliceSettings::default(),
            show_grid: true,
            point_size: 2.5,
            camera: OrbitCamera::default(),
            loaded_model: None,
            last_error: None,
        }
    }
}

impl RenderingSubsystem {
    /// Updates the primary view mode (`3D`, `Slice`, `Points`) while keeping legacy layer/shading fields synced.
    pub fn set_view_mode(&mut self, mode: ViewMode) {
        self.view_mode = mode;
        match mode {
            ViewMode::Mesh3D => {
                self.active_layer = ModelLayer::Mesh;
                if self.shading_mode == ShadingMode::Points {
                    self.shading_mode = ShadingMode::Solid;
                }
            }
            ViewMode::Slice => {
                if self
                    .loaded_model
                    .as_ref()
                    .is_some_and(|m| !m.mesh_triangles.is_empty())
                {
                    self.active_layer = ModelLayer::Mesh;
                } else {
                    self.active_layer = ModelLayer::PointCloud;
                }
            }
            ViewMode::Points => {
                self.active_layer = ModelLayer::PointCloud;
                self.shading_mode = ShadingMode::Points;
            }
        }
    }

    /// Loads an already-constructed `LoadedModel3D` (e.g. from a preset or reconstructed scan) into the viewport.
    pub fn load_loaded_model(&mut self, mut model: LoadedModel3D) -> &LoadedModel3D {
        if model.points.is_empty() && !model.mesh_vertices.is_empty() {
            model.points = model.mesh_vertices.clone();
        }
        self.camera.fit_model(&model);
        if !model.mesh_triangles.is_empty() {
            self.set_view_mode(ViewMode::Mesh3D);
            self.shading_mode = ShadingMode::Solid;
        } else {
            self.set_view_mode(ViewMode::Points);
        }
        self.last_error = None;
        self.loaded_model = Some(model);
        self.loaded_model.as_ref().unwrap()
    }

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

        Ok(self.load_loaded_model(model))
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

/// Computes a single cross-section plane along `axis` at normalized bounding-box coordinate `position_norm`.
pub fn compute_single_plane_slice(
    model: &LoadedModel3D,
    axis: SliceAxis,
    position_norm: f32,
    band_thickness: f32,
    index: usize,
    is_active: bool,
    orthogonal_mode: bool,
) -> TomographicSlice {
    let ax = axis.index();
    let (bmin, bmax) = if !model.mesh_triangles.is_empty() && !model.mesh_vertices.is_empty() {
        let mut mn = f32::INFINITY;
        let mut mx = f32::NEG_INFINITY;
        for v in &model.mesh_vertices {
            mn = mn.min(v.pos[ax]);
            mx = mx.max(v.pos[ax]);
        }
        (mn, mx)
    } else {
        (model.bounds_min[ax], model.bounds_max[ax])
    };
    let extent = (bmax - bmin).max(0.0);
    let pos_norm = position_norm.clamp(0.0, 1.0);
    let plane_coord = bmin + pos_norm * extent;

    let eps = (extent * 1e-5).max(1e-6);
    let effective_plane = if extent > 2.0 * eps {
        plane_coord.clamp(bmin + eps, bmax - eps)
    } else {
        plane_coord
    };

    let mut segments = Vec::new();
    for &[i0, i1, i2] in &model.mesh_triangles {
        let (Some(v0), Some(v1), Some(v2)) = (
            model.mesh_vertices.get(i0 as usize),
            model.mesh_vertices.get(i1 as usize),
            model.mesh_vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let verts = [v0, v1, v2];
        let d = [
            v0.pos[ax] - effective_plane,
            v1.pos[ax] - effective_plane,
            v2.pos[ax] - effective_plane,
        ];
        let s = [d[0] >= 0.0, d[1] >= 0.0, d[2] >= 0.0];
        if s[0] == s[1] && s[1] == s[2] {
            continue;
        }

        let mut hits: Vec<([f32; 3], [u8; 3])> = Vec::with_capacity(2);
        for (a, b) in [(0usize, 1usize), (1, 2), (2, 0)] {
            if s[a] != s[b] {
                let denom = d[b] - d[a];
                let t = if denom.abs() > 1e-12 {
                    (-d[a] / denom).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let mut pos = [
                    verts[a].pos[0] + t * (verts[b].pos[0] - verts[a].pos[0]),
                    verts[a].pos[1] + t * (verts[b].pos[1] - verts[a].pos[1]),
                    verts[a].pos[2] + t * (verts[b].pos[2] - verts[a].pos[2]),
                ];
                pos[ax] = plane_coord;
                let col = [
                    (verts[a].color[0] as f32
                        + t * (verts[b].color[0] as f32 - verts[a].color[0] as f32))
                        .clamp(0.0, 255.0) as u8,
                    (verts[a].color[1] as f32
                        + t * (verts[b].color[1] as f32 - verts[a].color[1] as f32))
                        .clamp(0.0, 255.0) as u8,
                    (verts[a].color[2] as f32
                        + t * (verts[b].color[2] as f32 - verts[a].color[2] as f32))
                        .clamp(0.0, 255.0) as u8,
                ];
                hits.push((pos, col));
            }
        }

        if hits.len() == 2 {
            let dx = hits[1].0[0] - hits[0].0[0];
            let dy = hits[1].0[1] - hits[0].0[1];
            let dz = hits[1].0[2] - hits[0].0[2];
            if dx * dx + dy * dy + dz * dz > 1e-10 {
                let avg_col = [
                    ((hits[0].1[0] as u16 + hits[1].1[0] as u16) / 2) as u8,
                    ((hits[0].1[1] as u16 + hits[1].1[1] as u16) / 2) as u8,
                    ((hits[0].1[2] as u16 + hits[1].1[2] as u16) / 2) as u8,
                ];
                segments.push(SliceSegment3D {
                    start: hits[0].0,
                    end: hits[1].0,
                    color: avg_col,
                });
            }
        }
    }

    let half_band = (extent * band_thickness.clamp(0.005, 0.25) * 0.5).max(1e-4);
    let source_pts = if !model.points.is_empty() {
        &model.points
    } else {
        &model.mesh_vertices
    };
    let mut sliced_points = Vec::new();
    for pt in source_pts {
        if (pt.pos[ax] - plane_coord).abs() <= half_band {
            let mut projected_pt = pt.clone();
            projected_pt.pos[ax] = plane_coord;
            sliced_points.push(projected_pt);
        }
    }

    let (u_ax, v_ax, _, _) = axis.orthogonal_axes();
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let mut any_2d = false;

    for seg in &segments {
        for p in [seg.start, seg.end] {
            any_2d = true;
            min_u = min_u.min(p[u_ax]);
            max_u = max_u.max(p[u_ax]);
            min_v = min_v.min(p[v_ax]);
            max_v = max_v.max(p[v_ax]);
        }
    }
    if !any_2d {
        for pt in &sliced_points {
            any_2d = true;
            min_u = min_u.min(pt.pos[u_ax]);
            max_u = max_u.max(pt.pos[u_ax]);
            min_v = min_v.min(pt.pos[v_ax]);
            max_v = max_v.max(pt.pos[v_ax]);
        }
    }

    let profile_extents_2d =
        any_2d.then_some(((max_u - min_u).max(0.0), (max_v - min_v).max(0.0)));

    let label = if orthogonal_mode {
        let plane_name = match axis {
            SliceAxis::X => "Sagittal X",
            SliceAxis::Y => "Axial Y",
            SliceAxis::Z => "Coronal Z",
        };
        format!("{plane_name} ({:+.2})", plane_coord)
    } else {
        format!("#{} {}={:+.2}", index + 1, axis.short_label(), plane_coord)
    };

    TomographicSlice {
        index,
        label,
        axis,
        position_norm: pos_norm,
        plane_coord,
        is_active,
        segments,
        sliced_points,
        profile_extents_2d,
    }
}

/// Computes the complete multi-slice tomographic stack (either `N` parallel slices or 3 orthogonal XYZ slices).
pub fn compute_multi_slice_stack(
    model: &LoadedModel3D,
    slice: &SliceSettings,
) -> Vec<TomographicSlice> {
    let planes = slice.resolved_planes();
    let total = planes.len().max(1);
    let active_idx = slice.active_slice_index.min(total - 1);
    let orth = matches!(slice.plane_mode, SlicePlaneMode::OrthogonalXyz);

    planes
        .into_iter()
        .enumerate()
        .map(|(idx, (axis, pos_norm))| {
            compute_single_plane_slice(
                model,
                axis,
                pos_norm,
                slice.band_thickness,
                idx,
                idx == active_idx,
                orth,
            )
        })
        .collect()
}

/// Samples a 2D `resolution × resolution` RGBA tomographic raster image for `slice_item`
/// when `model` contains a 3D volume (`VolumeData3D`). Top row corresponds to `+V`.
pub fn sample_volume_slice_rgba(
    model: &LoadedModel3D,
    slice_item: &TomographicSlice,
    resolution: usize,
) -> Option<Vec<u8>> {
    let vol = model.volume.as_ref()?;
    let res = resolution.max(4);
    let ax = slice_item.axis.index();
    let (u_ax, v_ax, _, _) = slice_item.axis.orthogonal_axes();

    let u_min = model.bounds_min[u_ax];
    let u_max = model.bounds_max[u_ax];
    let v_min = model.bounds_min[v_ax];
    let v_max = model.bounds_max[v_ax];
    let span = (u_max - u_min).max(v_max - v_min).max(1e-4) * 1.12;
    let u_mid = (u_min + u_max) * 0.5;
    let v_mid = (v_min + v_max) * 0.5;

    let mut rgba = vec![0u8; res * res * 4];
    for iy in 0..res {
        // Flip V vertically so +V is at top of 2D tomographic image
        let tv = 0.5 - (iy as f32 + 0.5) / res as f32;
        let v_coord = v_mid + tv * span;
        for ix in 0..res {
            let tu = (ix as f32 + 0.5) / res as f32 - 0.5;
            let u_coord = u_mid + tu * span;
            let mut p = [0.0_f32; 3];
            p[ax] = slice_item.plane_coord;
            p[u_ax] = u_coord;
            p[v_ax] = v_coord;

            let s = vol.sample_trilinear(p);
            let off = (iy * res + ix) * 4;
            rgba[off] = s[0];
            rgba[off + 1] = s[1];
            rgba[off + 2] = s[2];
            rgba[off + 3] = s[3];
        }
    }
    Some(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subsystems::presets::PresetsSubsystem;

    #[test]
    fn multi_slice_stack_generates_distinct_planes_across_cube_and_brain() {
        let presets = PresetsSubsystem::new();
        let cube = presets.load_preset_model("cube", None).unwrap();
        let brain = presets.load_preset_model("human_brain", None).unwrap();

        for axis in SliceAxis::ALL {
            let settings = SliceSettings {
                plane_mode: SlicePlaneMode::Parallel(axis),
                slice_count: 5,
                start_norm: 0.0,
                spacing_norm: 0.25,
                active_slice_index: 2,
                ..SliceSettings::default()
            };
            let stack = compute_multi_slice_stack(&cube, &settings);
            assert_eq!(stack.len(), 5);
            assert!(stack[2].is_active);
            for s in &stack {
                assert!(
                    !s.segments.is_empty(),
                    "expected non-empty slice contour for cube axis {:?}",
                    axis
                );
                let (w, h) = s.profile_extents_2d.expect("2D extents");
                assert!((w - 1.0).abs() < 0.02);
                assert!((h - 1.0).abs() < 0.02);
            }
        }

        // Orthogonal XYZ tri-planar mode on Human Brain + tomographic RGBA raster sampling
        let orth_settings = SliceSettings {
            plane_mode: SlicePlaneMode::OrthogonalXyz,
            active_slice_index: 1,
            ..SliceSettings::default()
        };
        let brain_stack = compute_multi_slice_stack(&brain, &orth_settings);
        assert_eq!(brain_stack.len(), 3);
        assert_eq!(brain_stack[0].axis, SliceAxis::X);
        assert_eq!(brain_stack[1].axis, SliceAxis::Y);
        assert_eq!(brain_stack[2].axis, SliceAxis::Z);
        for s in &brain_stack {
            assert!(!s.segments.is_empty(), "brain slice contour should exist");
            let raster =
                sample_volume_slice_rgba(&brain, s, 32).expect("brain volume raster should sample");
            let non_empty_px = raster.chunks_exact(4).filter(|px| px[3] > 0).count();
            assert!(non_empty_px > 40, "brain tomographic slice should have internal tissue");
        }
    }

    #[test]
    fn view_mode_switches_sync_legacy_layers() {
        let presets = PresetsSubsystem::new();
        let cube = presets.load_preset_model("cube", None).unwrap();
        let mut rendering = RenderingSubsystem::default();
        rendering.load_loaded_model(cube);

        assert_eq!(rendering.view_mode, ViewMode::Mesh3D);
        assert_eq!(rendering.active_layer, ModelLayer::Mesh);

        rendering.set_view_mode(ViewMode::Points);
        assert_eq!(rendering.view_mode, ViewMode::Points);
        assert_eq!(rendering.active_layer, ModelLayer::PointCloud);
        assert_eq!(rendering.shading_mode, ShadingMode::Points);

        rendering.set_view_mode(ViewMode::Slice);
        assert_eq!(rendering.view_mode, ViewMode::Slice);

        rendering.set_view_mode(ViewMode::Mesh3D);
        assert_eq!(rendering.view_mode, ViewMode::Mesh3D);
        assert_eq!(rendering.shading_mode, ShadingMode::Solid);
    }
}
