#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Ply,
    Obj,
    Stl,
    Glb,
    Gltf,
}

impl ExportFormat {
    pub const ALL: [Self; 5] = [Self::Ply, Self::Obj, Self::Stl, Self::Glb, Self::Gltf];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Ply => "ply",
            Self::Obj => "obj",
            Self::Stl => "stl",
            Self::Glb => "glb",
            Self::Gltf => "gltf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ply => "PLY (Point cloud and mesh)",
            Self::Obj => "OBJ (3D mesh + external textures)",
            Self::Stl => "STL (3D printing, no textures)",
            Self::Glb => "GLB (Portable embedded binary glTF)",
            Self::Gltf => "GLTF (3D scene interchange)",
        }
    }

    pub fn supports_textures(self) -> bool {
        matches!(self, Self::Obj | Self::Glb | Self::Gltf)
    }

    pub fn supports_point_cloud(self) -> bool {
        matches!(self, Self::Ply)
    }
}

/// Centralized export coordinator (Milestone 6 wires actual Open3D / Python validation).
pub struct ExportSubsystem {
    pub selected_format: ExportFormat,
    pub filename: String,
    pub output_dir: String,
    pub export_textures: bool,
}

impl Default for ExportSubsystem {
    fn default() -> Self {
        Self {
            selected_format: ExportFormat::Glb,
            filename: "model_export".to_string(),
            output_dir: "data/models".to_string(),
            export_textures: true,
        }
    }
}
