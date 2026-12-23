use std::f32::consts::{PI, TAU};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::error::AppError;
use crate::subsystems::ply_loader::{
    load_ply_file, write_ascii_ply, LoadedModel3D, Point3D, VolumeData3D,
};

/// Raw point cloud, opaque outward-CCW triangle mesh, and optional 3D tomographic volume
/// produced by a preset generator.
#[derive(Debug, Clone)]
pub struct RawPresetGeometry {
    pub points: Vec<Point3D>,
    pub mesh_vertices: Vec<Point3D>,
    pub mesh_triangles: Vec<[u32; 3]>,
    pub closed_surface: bool,
    pub volume: Option<VolumeData3D>,
}

/// Geometry or volume source backing a registered preset scan model.
#[derive(Clone)]
#[allow(dead_code)]
pub enum PresetSource {
    /// Built-in generator producing opaque surface mesh, point cloud, and optional tomographic volume.
    Procedural(fn() -> RawPresetGeometry),
    /// Pure 3D voxel volume source (`VolumeData3D`); surface mesh and point cloud are derived automatically.
    Volume(fn() -> VolumeData3D),
    /// Disk-backed PLY scan files (with optional raw RGBA volume file).
    PlyFiles {
        point_cloud_path: Option<PathBuf>,
        mesh_path: Option<PathBuf>,
        volume_raw_path: Option<PathBuf>,
        volume_dims: Option<[usize; 3]>,
    },
}

impl std::fmt::Debug for PresetSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Procedural(_) => write!(f, "Procedural(..)"),
            Self::Volume(_) => write!(f, "Volume(..)"),
            Self::PlyFiles {
                point_cloud_path,
                mesh_path,
                volume_raw_path,
                volume_dims,
            } => f
                .debug_struct("PlyFiles")
                .field("point_cloud_path", point_cloud_path)
                .field("mesh_path", mesh_path)
                .field("volume_raw_path", volume_raw_path)
                .field("volume_dims", volume_dims)
                .finish(),
        }
    }
}

/// Extensible schema describing a built-in or file-registered preset scan model.
#[derive(Debug, Clone)]
pub struct PresetModelDescriptor {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub source: PresetSource,
}

/// JSON manifest schema (`data/models/presets/<id>/preset.json` or `data/models/presets/*.json`)
/// allowing additional scanned PLY or volumetric models to be registered without recompiling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetManifestFile {
    pub id: String,
    pub name: String,
    #[serde(default = "default_manifest_category")]
    pub category: String,
    #[serde(default)]
    pub description: String,
    pub point_cloud_ply: Option<String>,
    pub mesh_ply: Option<String>,
    /// Optional raw RGBA8 voxel buffer file (`nx * ny * nz * 4` bytes) for tomographic slicing.
    pub volume_raw: Option<String>,
    pub volume_dims: Option<[usize; 3]>,
}

fn default_manifest_category() -> String {
    "Scanned Preset".to_string()
}

/// Registry and loader for built-in and custom preset 3D scan & tomographic models.
pub struct PresetsSubsystem {
    presets: Vec<PresetModelDescriptor>,
    pub selected_preset_id: String,
    pub active_preset_id: Option<String>,
}

impl Default for PresetsSubsystem {
    fn default() -> Self {
        Self::new()
    }
}

impl PresetsSubsystem {
    pub fn new() -> Self {
        let mut subsystem = Self {
            presets: Vec::new(),
            selected_preset_id: "cube".to_string(),
            active_preset_id: None,
        };
        subsystem.register_builtin_presets();
        subsystem
    }

    fn register_builtin_presets(&mut self) {
        self.register(PresetModelDescriptor {
            id: "cube".to_string(),
            name: "Solid Calibration Cube (100 mm)".to_string(),
            category: "Calibration".to_string(),
            description:
                "Opaque 6-face calibration cube with dense surface point cloud and internal structural core."
                    .to_string(),
            source: PresetSource::Procedural(generate_cube_preset),
        });

        self.register(PresetModelDescriptor {
            id: "human_brain".to_string(),
            name: "Human Brain (3D Cortex & MRI)".to_string(),
            category: "Anatomical MRI".to_string(),
            description:
                "Opaque bilateral cerebral cortex, cerebellum, and synthetic T1-MRI tomographic volume (gray/white matter, ventricles, corpus callosum)."
                    .to_string(),
            source: PresetSource::Procedural(generate_human_brain_preset),
        });

        self.register(PresetModelDescriptor {
            id: "ct_phantom".to_string(),
            name: "CT QA Cylinder Phantom".to_string(),
            category: "Tomography QA".to_string(),
            description:
                "Opaque cylindrical industrial/medical phantom containing multi-density internal contrast rods."
                    .to_string(),
            source: PresetSource::Procedural(generate_ct_phantom_preset),
        });
    }

    /// Registers or updates a preset descriptor by `id`.
    pub fn register(&mut self, descriptor: PresetModelDescriptor) {
        if let Some(existing) = self.presets.iter_mut().find(|p| p.id == descriptor.id) {
            *existing = descriptor;
        } else {
            self.presets.push(descriptor);
        }
        if self.selected_preset_id.is_empty() {
            if let Some(first) = self.presets.first() {
                self.selected_preset_id = first.id.clone();
            }
        }
    }

    pub fn presets(&self) -> &[PresetModelDescriptor] {
        &self.presets
    }

    pub fn get(&self, id: &str) -> Option<&PresetModelDescriptor> {
        self.presets.iter().find(|p| p.id == id)
    }

    pub fn selected_preset(&self) -> Option<&PresetModelDescriptor> {
        self.get(&self.selected_preset_id)
            .or_else(|| self.presets.first())
    }

    /// Scans `<models_dir>/presets` for optional `*.json` or `<subdir>/preset.json` manifests
    /// so new scanned PLY or volumetric models can be added on disk without code changes.
    pub fn discover_manifest_presets(&mut self, presets_root: &Path) -> usize {
        let Ok(entries) = fs::read_dir(presets_root) else {
            return 0;
        };
        let mut loaded = 0usize;

        for entry in entries.flatten() {
            let path = entry.path();
            let manifest_path = if path.is_file()
                && path.extension().and_then(|e| e.to_str()) == Some("json")
            {
                Some(path)
            } else if path.is_dir() && path.join("preset.json").is_file() {
                Some(path.join("preset.json"))
            } else {
                None
            };

            let Some(mpath) = manifest_path else {
                continue;
            };
            let Ok(raw) = fs::read_to_string(&mpath) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<PresetManifestFile>(&raw) else {
                continue;
            };
            let base_dir = mpath.parent().unwrap_or(presets_root);
            let pc_path = manifest.point_cloud_ply.map(|rel| base_dir.join(rel));
            let mesh_path = manifest.mesh_ply.map(|rel| base_dir.join(rel));
            let vol_path = manifest.volume_raw.map(|rel| base_dir.join(rel));
            if pc_path.as_ref().is_none_or(|p| !p.is_file())
                && mesh_path.as_ref().is_none_or(|p| !p.is_file())
                && vol_path.as_ref().is_none_or(|p| !p.is_file())
            {
                continue;
            }

            self.register(PresetModelDescriptor {
                id: manifest.id,
                name: manifest.name,
                category: manifest.category,
                description: manifest.description,
                source: PresetSource::PlyFiles {
                    point_cloud_path: pc_path,
                    mesh_path,
                    volume_raw_path: vol_path,
                    volume_dims: manifest.volume_dims,
                },
            });
            loaded += 1;
        }
        loaded
    }

    /// Loads or generates the requested preset as a `LoadedModel3D`.
    /// When `cache_root` is provided, standard PLY files are written so the Export pipeline
    /// (PLY/OBJ/STL/GLB/GLTF) works seamlessly on presets as well.
    pub fn load_preset_model(
        &self,
        id: &str,
        cache_root: Option<&Path>,
    ) -> Result<LoadedModel3D, AppError> {
        let desc = self
            .get(id)
            .ok_or_else(|| AppError::MissingModelFile(format!("Unknown preset model '{id}'")))?;

        match &desc.source {
            PresetSource::Procedural(generator) => {
                let geom = generator();
                Ok(materialize_preset_geometry(&desc.id, &desc.name, geom, cache_root))
            }
            PresetSource::Volume(vol_generator) => {
                let volume = vol_generator();
                let geom = extract_geometry_from_volume(volume);
                Ok(materialize_preset_geometry(&desc.id, &desc.name, geom, cache_root))
            }
            PresetSource::PlyFiles {
                point_cloud_path,
                mesh_path,
                volume_raw_path,
                volume_dims,
            } => {
                let mut points = match point_cloud_path {
                    Some(p) if p.is_file() => load_ply_file(p)?.0,
                    _ => Vec::new(),
                };
                let (mut mesh_vertices, mut mesh_triangles) = match mesh_path {
                    Some(p) if p.is_file() => load_ply_file(p)?,
                    _ => (Vec::new(), Vec::new()),
                };

                let mut loaded_vol: Option<VolumeData3D> = None;
                if let (Some(vpath), Some(dims)) = (volume_raw_path, volume_dims) {
                    if vpath.is_file() {
                        if let Ok(bytes) = fs::read(vpath) {
                            let expected = dims[0] * dims[1] * dims[2] * 4;
                            if bytes.len() == expected {
                                let voxels: Vec<[u8; 4]> = bytes
                                    .chunks_exact(4)
                                    .map(|c| [c[0], c[1], c[2], c[3]])
                                    .collect();
                                loaded_vol =
                                    Some(VolumeData3D::new(*dims, [-0.5; 3], [0.5; 3], voxels));
                            }
                        }
                    }
                }

                if points.is_empty() && mesh_vertices.is_empty() {
                    if let Some(vol) = loaded_vol.take() {
                        let derived = extract_geometry_from_volume(vol);
                        points = derived.points;
                        mesh_vertices = derived.mesh_vertices;
                        mesh_triangles = derived.mesh_triangles;
                        loaded_vol = derived.volume;
                    }
                }

                if points.is_empty() && !mesh_vertices.is_empty() {
                    points = mesh_vertices.clone();
                }
                if points.is_empty() && mesh_vertices.is_empty() {
                    return Err(AppError::MissingModelFile(format!(
                        "Preset '{}' has no readable geometry or volume files.",
                        desc.name
                    )));
                }
                let model = LoadedModel3D::from_parts(
                    desc.name.clone(),
                    point_cloud_path.as_ref().map(|p| p.display().to_string()),
                    mesh_path.as_ref().map(|p| p.display().to_string()),
                    points,
                    mesh_vertices,
                    mesh_triangles,
                )
                .with_volume(loaded_vol);
                Ok(model)
            }
        }
    }
}

fn materialize_preset_geometry(
    id: &str,
    name: &str,
    geom: RawPresetGeometry,
    cache_root: Option<&Path>,
) -> LoadedModel3D {
    let mut pc_path_str: Option<String> = None;
    let mut mesh_path_str: Option<String> = None;

    if let Some(root) = cache_root {
        let dir = root.join(id);
        let pc_file = dir.join("point_cloud.ply");
        let mesh_file = dir.join("model.ply");
        if !geom.points.is_empty() && write_ascii_ply(&pc_file, &geom.points, &[]).is_ok() {
            pc_path_str = Some(pc_file.display().to_string());
        }
        if !geom.mesh_vertices.is_empty()
            && write_ascii_ply(&mesh_file, &geom.mesh_vertices, &geom.mesh_triangles).is_ok()
        {
            mesh_path_str = Some(mesh_file.display().to_string());
        }
    }

    LoadedModel3D::from_parts(
        name.to_string(),
        pc_path_str,
        mesh_path_str,
        geom.points,
        geom.mesh_vertices,
        geom.mesh_triangles,
    )
    .with_closed_surface(geom.closed_surface)
    .with_volume(geom.volume)
}

/// Derives an outward-facing CCW voxel-boundary surface mesh and surface point cloud
/// automatically from any `VolumeData3D` source (`alpha >= 24` treated as solid interior).
pub fn extract_geometry_from_volume(volume: VolumeData3D) -> RawPresetGeometry {
    let [nx, ny, nz] = volume.dims;
    let dx = (volume.bounds_max[0] - volume.bounds_min[0]) / nx.max(1) as f32;
    let dy = (volume.bounds_max[1] - volume.bounds_min[1]) / ny.max(1) as f32;
    let dz = (volume.bounds_max[2] - volume.bounds_min[2]) / nz.max(1) as f32;

    let is_solid = |ix: isize, iy: isize, iz: isize| -> bool {
        if ix < 0 || iy < 0 || iz < 0 || ix >= nx as isize || iy >= ny as isize || iz >= nz as isize
        {
            return false;
        }
        volume.get_voxel(ix as usize, iy as usize, iz as usize)[3] >= 24
    };

    let neighbor_dirs: [([isize; 3], [[f32; 3]; 4]); 6] = [
        ([1, 0, 0], [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]]),
        ([-1, 0, 0], [[0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]]),
        ([0, 1, 0], [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]]),
        ([0, -1, 0], [[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]]),
        ([0, 0, 1], [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
        ([0, 0, -1], [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]),
    ];

    let mut mesh_vertices = Vec::new();
    let mut mesh_triangles = Vec::new();
    let mut points = Vec::new();

    for iz in 0..nz {
        for iy in 0..ny {
            for ix in 0..nx {
                let vox = volume.get_voxel(ix, iy, iz);
                if vox[3] < 24 {
                    continue;
                }
                let color = [vox[0], vox[1], vox[2]];
                let base_x = volume.bounds_min[0] + ix as f32 * dx;
                let base_y = volume.bounds_min[1] + iy as f32 * dy;
                let base_z = volume.bounds_min[2] + iz as f32 * dz;
                let mut is_boundary = false;

                for ( step, corners) in &neighbor_dirs {
                    if !is_solid(
                        ix as isize + step[0],
                        iy as isize + step[1],
                        iz as isize + step[2],
                    ) {
                        is_boundary = true;
                        let v_base = mesh_vertices.len() as u32;
                        for c in corners {
                            mesh_vertices.push(Point3D {
                                pos: [base_x + c[0] * dx, base_y + c[1] * dy, base_z + c[2] * dz],
                                color,
                            });
                        }
                        mesh_triangles.push([v_base, v_base + 1, v_base + 2]);
                        mesh_triangles.push([v_base, v_base + 2, v_base + 3]);
                    }
                }
                if is_boundary {
                    points.push(Point3D {
                        pos: [base_x + 0.5 * dx, base_y + 0.5 * dy, base_z + 0.5 * dz],
                        color,
                    });
                }
            }
        }
    }

    RawPresetGeometry {
        points,
        mesh_vertices,
        mesh_triangles,
        closed_surface: true,
        volume: Some(volume),
    }
}

/// Generates a centered 1.0-unit (`[-0.5, 0.5]^3`) opaque solid calibration cube with:
/// - Watertight outward-CCW 6-face mesh (768 triangles)
/// - Dense surface point cloud (1,944 points)
/// - Solid `40×40×40` tomographic volume (outer calibration shell, structural frame, and core)
pub fn generate_cube_preset() -> RawPresetGeometry {
    let half = 0.5_f32;
    let mesh_subdiv: usize = 8;
    let point_subdiv: usize = 18;

    let faces: [([f32; 3], [f32; 3], [f32; 3], [u8; 3]); 6] = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [59, 130, 246]),   // +Z Front (Blue)
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [20, 184, 166]), // -Z Back (Teal)
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [239, 68, 68]),   // +X Right (Coral)
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [245, 158, 11]),  // -X Left (Amber)
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [34, 197, 94]),   // +Y Top (Emerald)
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [148, 163, 184]), // -Y Bottom (Slate)
    ];

    let verts_per_side = mesh_subdiv + 1;
    let mut mesh_vertices = Vec::with_capacity(6 * verts_per_side * verts_per_side);
    let mut mesh_triangles = Vec::with_capacity(6 * mesh_subdiv * mesh_subdiv * 2);
    let mut points = Vec::with_capacity(6 * point_subdiv * point_subdiv);

    for (face_idx, (n, u, v, base_rgb)) in faces.iter().enumerate() {
        let base_vertex = mesh_vertices.len() as u32;

        for iy in 0..=mesh_subdiv {
            let tv = -half + (iy as f32 / mesh_subdiv as f32) * (2.0 * half);
            for ix in 0..=mesh_subdiv {
                let tu = -half + (ix as f32 / mesh_subdiv as f32) * (2.0 * half);
                let pos = [
                    n[0] * half + u[0] * tu + v[0] * tv,
                    n[1] * half + u[1] * tu + v[1] * tv,
                    n[2] * half + u[2] * tu + v[2] * tv,
                ];
                let edge_dist = (tu.abs().max(tv.abs()) / half).clamp(0.0, 1.0);
                let tone = 1.0 - 0.14 * edge_dist * edge_dist;
                let color = [
                    (base_rgb[0] as f32 * tone).clamp(0.0, 255.0) as u8,
                    (base_rgb[1] as f32 * tone).clamp(0.0, 255.0) as u8,
                    (base_rgb[2] as f32 * tone).clamp(0.0, 255.0) as u8,
                ];
                mesh_vertices.push(Point3D { pos, color });
            }
        }

        let stride = verts_per_side as u32;
        for iy in 0..(mesh_subdiv as u32) {
            for ix in 0..(mesh_subdiv as u32) {
                let v00 = base_vertex + iy * stride + ix;
                let v10 = v00 + 1;
                let v01 = v00 + stride;
                let v11 = v01 + 1;
                mesh_triangles.push([v00, v10, v11]);
                mesh_triangles.push([v00, v11, v01]);
            }
        }

        for iy in 0..point_subdiv {
            let tv = -half + ((iy as f32 + 0.5) / point_subdiv as f32) * (2.0 * half);
            for ix in 0..point_subdiv {
                let tu = -half + ((ix as f32 + 0.5) / point_subdiv as f32) * (2.0 * half);
                let hash = ((face_idx * 73856093) ^ (ix * 19349663) ^ (iy * 83492791)) & 0xFF;
                let jitter = ((hash as f32 / 255.0) - 0.5) * 0.003;
                let pos = [
                    n[0] * (half + jitter) + u[0] * tu + v[0] * tv,
                    n[1] * (half + jitter) + u[1] * tu + v[1] * tv,
                    n[2] * (half + jitter) + u[2] * tu + v[2] * tv,
                ];
                let edge_dist = (tu.abs().max(tv.abs()) / half).clamp(0.0, 1.0);
                let tone = 1.0 - 0.12 * edge_dist;
                let color = [
                    (base_rgb[0] as f32 * tone).clamp(0.0, 255.0) as u8,
                    (base_rgb[1] as f32 * tone).clamp(0.0, 255.0) as u8,
                    (base_rgb[2] as f32 * tone).clamp(0.0, 255.0) as u8,
                ];
                points.push(Point3D { pos, color });
            }
        }
    }

    // Solid internal calibration volume (`40×40×40`) with outer wall, polymer matrix, and dense core.
    let vdim = 40usize;
    let mut voxels = Vec::with_capacity(vdim * vdim * vdim);
    for iz in 0..vdim {
        let z = -half + (iz as f32 / (vdim - 1) as f32) * (2.0 * half);
        for iy in 0..vdim {
            let y = -half + (iy as f32 / (vdim - 1) as f32) * (2.0 * half);
            for ix in 0..vdim {
                let x = -half + (ix as f32 / (vdim - 1) as f32) * (2.0 * half);
                let cheb = x.abs().max(y.abs()).max(z.abs());
                let rad = (x * x + y * y + z * z).sqrt();

                let rgba = if cheb >= 0.42 {
                    // Outer anodized shell tinted toward dominant face color
                    if z >= cheb - 1e-4 {
                        [59, 130, 246, 255]
                    } else if -z >= cheb - 1e-4 {
                        [20, 184, 166, 255]
                    } else if x >= cheb - 1e-4 {
                        [239, 68, 68, 255]
                    } else if -x >= cheb - 1e-4 {
                        [245, 158, 11, 255]
                    } else if y >= cheb - 1e-4 {
                        [34, 197, 94, 255]
                    } else {
                        [148, 163, 184, 255]
                    }
                } else if rad <= 0.19 {
                    // High-density calibration reference sphere in center
                    [236, 242, 250, 255]
                } else if (x.abs() < 0.055 && y.abs() < 0.055)
                    || (y.abs() < 0.055 && z.abs() < 0.055)
                    || (x.abs() < 0.055 && z.abs() < 0.055)
                {
                    // Orthogonal calibration cross struts
                    [180, 198, 224, 255]
                } else {
                    // Solid structural interior matrix
                    [116, 134, 160, 248]
                };
                voxels.push(rgba);
            }
        }
    }
    let volume = VolumeData3D::new([vdim, vdim, vdim], [-half; 3], [half; 3], voxels);

    RawPresetGeometry {
        points,
        mesh_vertices,
        mesh_triangles,
        closed_surface: true,
        volume: Some(volume),
    }
}

/// Evaluates cortical gyri/sulci wave displacement in `[-1.0, 1.0]`.
fn cortical_gyri_wave(p: [f32; 3]) -> f32 {
    let w1 = (p[0] * 19.0 + (p[2] * 11.0).sin() * 1.4).sin()
        * (p[1] * 17.0 + (p[0] * 9.0).cos() * 1.2).cos();
    let w2 = (p[2] * 21.0 + (p[1] * 13.0).sin() * 1.3).sin() * (p[0] * 15.0).cos();
    (0.6 * w1 + 0.4 * w2).clamp(-1.0, 1.0)
}

/// Maps a unit sphere direction `dir` into an anatomical 3D Human Brain outer cortical surface point
/// and returns `(position, rgb_color)`.
fn brain_surface_point(dir: [f32; 3]) -> ([f32; 3], [u8; 3]) {
    let [dx, dy, dz] = dir;

    // Base cranial proportions: X (bilateral width), Y (dorsal-ventral), Z (frontal +Z, occipital -Z)
    let frontal_taper = if dz > 0.0 {
        1.0 - 0.14 * dz * dz
    } else {
        1.0 - 0.05 * dz * dz
    };
    let mut rx = 0.43 * frontal_taper;
    let mut ry = if dy >= 0.0 { 0.37 } else { 0.28 };
    let rz = 0.53;

    // Temporal lobe lateral prominence & Sylvian indentation
    let temporal = (-((dy + 0.22) * 4.5).powi(2)).exp() * (-((dz - 0.02) * 2.2).powi(2)).exp();
    rx += 0.045 * temporal * dx.abs();
    let sylvian =
        (-((dy + 0.04 - 0.12 * dz) * 9.0).powi(2)).exp() * (dx.abs() - 0.35).max(0.0);
    rx -= 0.055 * sylvian;

    // Deep longitudinal interhemispheric fissure along x = 0 (strongest dorsally & at poles)
    let dorsal_mask = (dy + 0.35).clamp(0.0, 1.0);
    let fissure = (-(dx / 0.13).powi(2)).exp() * dorsal_mask;

    // Inferior-posterior cerebellar lobes
    let cereb_mask =
        ((-dy - 0.15).max(0.0) * 2.4).clamp(0.0, 1.0) * ((-dz - 0.12).max(0.0) * 2.2).clamp(0.0, 1.0);
    ry += 0.075 * cereb_mask * (1.0 - 0.55 * (-(dx / 0.11).powi(2)).exp());

    let base = [dx * rx, dy * ry * (1.0 - 0.21 * fissure), dz * rz * (1.0 - 0.09 * fissure)];
    let gyri = if cereb_mask > 0.25 {
        // Fine horizontal cerebellar folia
        (base[1] * 62.0 + (base[0] * 10.0).cos() * 0.5).sin() * 0.55
    } else {
        cortical_gyri_wave(base)
    };

    let disp = 0.017 * gyri * (1.0 - 0.65 * fissure);
    let pos = [
        base[0] + dx * disp,
        base[1] + dy * disp + 0.03,
        base[2] + dz * disp,
    ];

    // Opaque anatomical cortical shading (sulci darker rose-taupe, gyri warm grey-ivory)
    let sulcal_t = (0.5 + 0.5 * gyri).clamp(0.0, 1.0) * (1.0 - 0.35 * fissure);
    let color = if cereb_mask > 0.25 {
        [
            (152.0 + 46.0 * sulcal_t) as u8,
            (118.0 + 40.0 * sulcal_t) as u8,
            (122.0 + 38.0 * sulcal_t) as u8,
        ]
    } else {
        [
            (156.0 + 62.0 * sulcal_t) as u8,
            (124.0 + 56.0 * sulcal_t) as u8,
            (126.0 + 54.0 * sulcal_t) as u8,
        ]
    };
    (pos, color)
}

/// Generates an opaque 3D Human Brain preset paired with a synthetic 3D T1-MRI tomographic volume.
pub fn generate_human_brain_preset() -> RawPresetGeometry {
    let lat_steps: usize = 44;
    let lon_steps: usize = 64;

    let mut mesh_vertices = Vec::with_capacity((lat_steps + 1) * lon_steps);
    let mut mesh_triangles = Vec::with_capacity(lat_steps * lon_steps * 2);

    // Closed UV-sphere grid with poles slightly clamped to avoid degenerate zero-area triangles.
    for ilat in 0..=lat_steps {
        let v = ilat as f32 / lat_steps as f32;
        let phi = -0.495 * PI + v * 0.99 * PI; // -pi/2 (bottom) .. +pi/2 (top)
        let cp = phi.cos();
        let sp = phi.sin();

        for ilon in 0..lon_steps {
            let theta = (ilon as f32 / lon_steps as f32) * TAU;
            // Choose parametrization with u × v pointing outward (+r):
            // dir(theta, phi) = [cp * sin(theta), sp, cp * cos(theta)]
            let dir = [cp * theta.sin(), sp, cp * theta.cos()];
            let (pos, color) = brain_surface_point(dir);
            mesh_vertices.push(Point3D { pos, color });
        }
    }

    let stride = lon_steps as u32;
    for ilat in 0..(lat_steps as u32) {
        for ilon in 0..stride {
            let next_lon = (ilon + 1) % stride;
            let v00 = ilat * stride + ilon;
            let v10 = ilat * stride + next_lon;
            let v01 = (ilat + 1) * stride + ilon;
            let v11 = (ilat + 1) * stride + next_lon;
            mesh_triangles.push([v00, v10, v11]);
            mesh_triangles.push([v00, v11, v01]);
        }
    }

    // Build 3D T1-MRI tomographic volume (`52 × 44 × 60`) with gray matter, white matter,
    // corpus callosum, lateral ventricles, thalamus, and cerebellum.
    let dims = [52usize, 44, 60];
    let bmin = [-0.48_f32, -0.36, -0.58];
    let bmax = [0.48_f32, 0.44, 0.58];
    let mut voxels = Vec::with_capacity(dims[0] * dims[1] * dims[2]);
    let mut points = Vec::with_capacity(3600);

    for (ilat_idx, pt) in mesh_vertices.iter().enumerate() {
        if ilat_idx % 1 == 0 {
            points.push(pt.clone());
        }
    }

    for iz in 0..dims[2] {
        let z = bmin[2] + (iz as f32 / (dims[2] - 1) as f32) * (bmax[2] - bmin[2]);
        for iy in 0..dims[1] {
            let y = bmin[1] + (iy as f32 / (dims[1] - 1) as f32) * (bmax[1] - bmin[1]);
            for ix in 0..dims[0] {
                let x = bmin[0] + (ix as f32 / (dims[0] - 1) as f32) * (bmax[0] - bmin[0]);
                voxels.push(evaluate_brain_mri_voxel([x, y, z]));
            }
        }
    }

    let volume = VolumeData3D::new(dims, bmin, bmax, voxels);

    RawPresetGeometry {
        points,
        mesh_vertices,
        mesh_triangles,
        closed_surface: true,
        volume: Some(volume),
    }
}

/// Evaluates synthetic T1-weighted MRI tissue color & density at 3D point `p = [x, y, z]`.
fn evaluate_brain_mri_voxel(p: [f32; 3]) -> [u8; 4] {
    let [x, mut y, z] = p;
    y -= 0.03;

    // Left / right cerebral hemisphere ellipsoids + interhemispheric fissure
    let frontal_taper = if z > 0.0 {
        1.0 - 0.13 * (z / 0.54).powi(2)
    } else {
        1.0 - 0.04 * (z / 0.54).powi(2)
    };
    let rx = (0.43 * frontal_taper).max(0.15);
    let ry = if y >= 0.0 { 0.37 } else { 0.28 };
    let rz = 0.53;

    let ellip_r = ((x / rx).powi(2) + (y / ry).powi(2) + (z / rz).powi(2)).sqrt();
    let gyri = cortical_gyri_wave([x, y, z]);

    // Longitudinal medial fissure cleft (spares the central corpus callosum region)
    let callosum_bridge =
        (x.abs() < 0.15) && (y > -0.02 && y < 0.12) && (z > -0.24 && z < 0.22);
    let fissure_cut = !callosum_bridge
        && x.abs() < 0.024 + 0.014 * (y + 0.25).max(0.0)
        && (y > 0.06 || z.abs() > 0.18);

    // Cerebellum (inferior-posterior) & central brainstem
    let cereb_r = (((x.abs() - 0.15).max(0.0) / 0.18).powi(2)
        + ((y + 0.21) / 0.12).powi(2)
        + ((z + 0.28) / 0.18).powi(2))
    .sqrt();
    let stem_r = ((x / 0.075).powi(2) + ((y + 0.24) / 0.14).powi(2) + ((z + 0.08) / 0.085).powi(2))
        .sqrt();

    let in_cerebrum = !fissure_cut && ellip_r <= (1.0 + 0.035 * gyri);
    let in_cerebellum = cereb_r <= 1.0 && x.abs() > 0.014;
    let in_stem = stem_r <= 1.0;

    if !in_cerebrum && !in_cerebellum && !in_stem {
        return [0, 0, 0, 0];
    }

    // 1. Bilateral Lateral Ventricles (dark T1 CSF cavities)
    let vent_x = (x.abs() - 0.075) / 0.052;
    let vent_y = (y - (0.03 - 0.08 * (z / 0.24).powi(2))) / 0.055;
    let vent_z = (z + 0.01) / 0.21;
    if vent_x * vent_x + vent_y * vent_y + vent_z * vent_z <= 1.0 {
        return [28, 36, 52, 255];
    }

    // 2. Corpus Callosum (bright T1 commissural white-matter arch)
    let cc_arch_y = 0.095 - 0.11 * (z / 0.24).powi(2);
    if x.abs() < 0.13 && (y - cc_arch_y).abs() < 0.028 && z > -0.23 && z < 0.22 {
        return [238, 236, 244, 255];
    }

    // 3. Thalamus / Deep Gray Nuclei
    let thal_r = (((x.abs() - 0.085) / 0.065).powi(2)
        + ((y + 0.045) / 0.055).powi(2)
        + ((z + 0.03) / 0.11).powi(2))
    .sqrt();
    if thal_r <= 1.0 {
        return [154, 146, 158, 255];
    }

    // 4. Brainstem
    if in_stem && !in_cerebrum {
        return [196, 192, 204, 255];
    }

    // 5. Cerebellum with branching white-matter arbor vitae
    if in_cerebellum && !in_cerebrum {
        let folia = ((y * 75.0 + (z * 35.0).sin()).sin()).abs();
        return if cereb_r < 0.58 || folia > 0.72 {
            [214, 208, 218, 255]
        } else {
            [142, 130, 138, 252]
        };
    }

    // 6. Cerebral Cortex (Gray Matter ribbon with sulcal infoldings) vs Subcortical White Matter
    let cortex_boundary = 0.83 + 0.065 * gyri;
    if ellip_r >= cortex_boundary || x.abs() < 0.052 {
        let shade = (134.0 + 22.0 * (0.5 + 0.5 * gyri)) as u8;
        [shade + 8, shade, shade + 10, 252]
    } else {
        let wm = (218.0 + 14.0 * (1.0 - ellip_r)) as u8;
        [wm, wm - 2, wm + 4, 255]
    }
}

/// Generates an opaque cylindrical CT Quality-Assurance Phantom with internal multi-density rods.
pub fn generate_ct_phantom_preset() -> RawPresetGeometry {
    let radius = 0.45_f32;
    let half_h = 0.42_f32;
    let radial_seg: usize = 48;
    let height_seg: usize = 12;
    let ring_seg: usize = 8;

    let mut mesh_vertices = Vec::new();
    let mut mesh_triangles = Vec::new();
    let mut points = Vec::new();

    // Outer cylindrical mantle (outward CCW)
    let mantle_base = mesh_vertices.len() as u32;
    for iy in 0..=height_seg {
        let y = -half_h + (iy as f32 / height_seg as f32) * (2.0 * half_h);
        for ir in 0..radial_seg {
            let ang = (ir as f32 / radial_seg as f32) * TAU;
            let pos = [radius * ang.sin(), y, radius * ang.cos()];
            let color = [96, 165, 250];
            mesh_vertices.push(Point3D { pos, color });
            points.push(Point3D { pos, color });
        }
    }
    let stride = radial_seg as u32;
    for iy in 0..(height_seg as u32) {
        for ir in 0..stride {
            let next = (ir + 1) % stride;
            let v00 = mantle_base + iy * stride + ir;
            let v10 = mantle_base + iy * stride + next;
            let v01 = mantle_base + (iy + 1) * stride + ir;
            let v11 = mantle_base + (iy + 1) * stride + next;
            mesh_triangles.push([v00, v10, v11]);
            mesh_triangles.push([v00, v11, v01]);
        }
    }

    // Top (+Y) and Bottom (-Y) end caps (outward CCW)
    for &(y_cap, is_top, cap_col) in &[
        (half_h, true, [125, 185, 252]),
        (-half_h, false, [75, 135, 215]),
    ] {
        let center_idx = mesh_vertices.len() as u32;
        mesh_vertices.push(Point3D {
            pos: [0.0, y_cap, 0.0],
            color: cap_col,
        });
        points.push(Point3D {
            pos: [0.0, y_cap, 0.0],
            color: cap_col,
        });

        let rings_base = mesh_vertices.len() as u32;
        for iring in 1..=ring_seg {
            let r = radius * (iring as f32 / ring_seg as f32);
            for ir in 0..radial_seg {
                let ang = (ir as f32 / radial_seg as f32) * TAU;
                let pos = [r * ang.sin(), y_cap, r * ang.cos()];
                mesh_vertices.push(Point3D { pos, color: cap_col });
                points.push(Point3D { pos, color: cap_col });
            }
        }

        // Inner fan around center
        for ir in 0..stride {
            let next = (ir + 1) % stride;
            if is_top {
                mesh_triangles.push([center_idx, rings_base + ir, rings_base + next]);
            } else {
                mesh_triangles.push([center_idx, rings_base + next, rings_base + ir]);
            }
        }
        // Concentric cap rings
        for iring in 0..((ring_seg - 1) as u32) {
            let r0 = rings_base + iring * stride;
            let r1 = rings_base + (iring + 1) * stride;
            for ir in 0..stride {
                let next = (ir + 1) % stride;
                if is_top {
                    mesh_triangles.push([r0 + ir, r1 + ir, r1 + next]);
                    mesh_triangles.push([r0 + ir, r1 + next, r0 + next]);
                } else {
                    mesh_triangles.push([r0 + ir, r1 + next, r1 + ir]);
                    mesh_triangles.push([r0 + ir, r0 + next, r1 + next]);
                }
            }
        }
    }

    // 3D CT phantom volume (`48 × 40 × 48`) with 4 internal contrast insert rods
    let dims = [48usize, 40, 48];
    let bmin = [-0.48_f32, -0.45, -0.48];
    let bmax = [0.48_f32, 0.45, 0.48];
    let mut voxels = Vec::with_capacity(dims[0] * dims[1] * dims[2]);
    let rods: [([f32; 2], f32, [u8; 4]); 4] = [
        ([0.19, 0.0], 0.095, [245, 248, 255, 255]),  // High-density bone insert
        ([-0.19, 0.0], 0.095, [30, 41, 59, 255]),    // Low-density air chamber
        ([0.0, 0.19], 0.085, [251, 191, 36, 255]),   // Acrylic contrast rod
        ([0.0, -0.19], 0.085, [52, 211, 153, 255]),  // Polyethylene insert
    ];

    for iz in 0..dims[2] {
        let z = bmin[2] + (iz as f32 / (dims[2] - 1) as f32) * (bmax[2] - bmin[2]);
        for iy in 0..dims[1] {
            let y = bmin[1] + (iy as f32 / (dims[1] - 1) as f32) * (bmax[1] - bmin[1]);
            for ix in 0..dims[0] {
                let x = bmin[0] + (ix as f32 / (dims[0] - 1) as f32) * (bmax[0] - bmin[0]);
                let r_xz = (x * x + z * z).sqrt();
                if r_xz > radius || y.abs() > half_h {
                    voxels.push([0, 0, 0, 0]);
                    continue;
                }
                let mut vox = if r_xz > radius - 0.04 {
                    [96, 165, 250, 255]
                } else {
                    [135, 148, 168, 248]
                };
                if y.abs() < half_h - 0.05 {
                    for &(center_xz, rod_r, rod_col) in &rods {
                        let dx = x - center_xz[0];
                        let dz = z - center_xz[1];
                        if dx * dx + dz * dz <= rod_r * rod_r {
                            vox = rod_col;
                            break;
                        }
                    }
                }
                voxels.push(vox);
            }
        }
    }

    RawPresetGeometry {
        points,
        mesh_vertices,
        mesh_triangles,
        closed_surface: true,
        volume: Some(VolumeData3D::new(dims, bmin, bmax, voxels)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_presets_load_with_opaque_geometry_and_tomographic_volumes() {
        let subsystem = PresetsSubsystem::new();
        assert!(subsystem.presets().len() >= 3);

        for id in ["cube", "human_brain", "ct_phantom"] {
            let model = subsystem
                .load_preset_model(id, None)
                .unwrap_or_else(|e| panic!("preset {id} should load: {e}"));
            assert!(model.closed_surface, "{id} should be marked closed_surface");
            assert!(!model.points.is_empty(), "{id} should have point cloud");
            assert!(!model.mesh_triangles.is_empty(), "{id} should have mesh");
            let vol = model
                .volume
                .as_ref()
                .unwrap_or_else(|| panic!("{id} should carry tomographic volume"));
            // Center or interior of each preset must have non-zero tomographic density
            let sample = vol.sample_trilinear([0.05, 0.0, 0.05]);
            assert!(sample[3] > 0, "{id} interior volume sample should be non-empty");
        }
    }

    #[test]
    fn cube_preset_has_outward_ccw_normals_and_dense_points() {
        let subsystem = PresetsSubsystem::new();
        let model = subsystem
            .load_preset_model("cube", None)
            .expect("cube preset should load");

        assert_eq!(model.points.len(), 6 * 18 * 18);
        assert_eq!(model.mesh_triangles.len(), 6 * 8 * 8 * 2);

        for &[i0, i1, i2] in &model.mesh_triangles {
            let p0 = model.mesh_vertices[i0 as usize].pos;
            let p1 = model.mesh_vertices[i1 as usize].pos;
            let p2 = model.mesh_vertices[i2 as usize].pos;
            let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let c = [
                (p0[0] + p1[0] + p2[0]) / 3.0,
                (p0[1] + p1[1] + p2[1]) / 3.0,
                (p0[2] + p1[2] + p2[2]) / 3.0,
            ];
            let dot = n[0] * c[0] + n[1] * c[1] + n[2] * c[2];
            assert!(dot > 0.0, "cube triangle normal should point outward");
        }
    }

    #[test]
    fn pure_volume_source_derives_mesh_and_points_automatically() {
        fn tiny_volume() -> VolumeData3D {
            let dims = [6, 6, 6];
            let mut voxels = vec![[0u8; 4]; 216];
            for iz in 1..5 {
                for iy in 1..5 {
                    for ix in 1..5 {
                        voxels[iz * 36 + iy * 6 + ix] = [200, 120, 80, 255];
                    }
                }
            }
            VolumeData3D::new(dims, [-0.5; 3], [0.5; 3], voxels)
        }

        let mut presets = PresetsSubsystem::new();
        presets.register(PresetModelDescriptor {
            id: "vol_test".to_string(),
            name: "Volume Test".to_string(),
            category: "Test".to_string(),
            description: "Derived from pure VolumeData3D".to_string(),
            source: PresetSource::Volume(tiny_volume),
        });

        let model = presets
            .load_preset_model("vol_test", None)
            .expect("pure volume preset should derive mesh & points");
        assert!(!model.mesh_triangles.is_empty());
        assert!(!model.points.is_empty());
        assert!(model.volume.is_some());
    }

    #[test]
    fn discovers_custom_json_ply_preset_manifest() {
        let dir = std::env::temp_dir().join("scanner_studio_preset_manifest_test");
        let _ = fs::remove_dir_all(&dir);
        let sub = dir.join("sample_tetra");
        fs::create_dir_all(&sub).unwrap();

        let verts = vec![
            Point3D { pos: [0.0, 0.0, 0.0], color: [255, 0, 0] },
            Point3D { pos: [1.0, 0.0, 0.0], color: [0, 255, 0] },
            Point3D { pos: [0.0, 1.0, 0.0], color: [0, 0, 255] },
        ];
        write_ascii_ply(&sub.join("model.ply"), &verts, &[[0, 1, 2]]).unwrap();
        fs::write(
            sub.join("preset.json"),
            r#"{"id":"sample_tetra","name":"Sample Triangle","category":"Custom","description":"Test","mesh_ply":"model.ply"}"#,
        )
        .unwrap();

        let mut presets = PresetsSubsystem::new();
        let added = presets.discover_manifest_presets(&dir);
        assert_eq!(added, 1);

        let loaded = presets
            .load_preset_model("sample_tetra", None)
            .expect("manifest preset should load");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(loaded.mesh_triangles.len(), 1);
        assert_eq!(loaded.points.len(), 3);
    }
}
