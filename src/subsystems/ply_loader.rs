use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

use crate::core::error::AppError;

#[derive(Debug, Clone)]
pub struct Point3D {
    pub pos: [f32; 3],
    pub color: [u8; 3],
}

/// Regular 3D tomographic voxel grid (`dims = [nx, ny, nz]`) storing `[R, G, B, density]` per voxel.
/// `voxels[z * (ny * nx) + y * nx + x][3] == 0` represents empty exterior air.
#[derive(Debug, Clone)]
pub struct VolumeData3D {
    pub dims: [usize; 3],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub voxels: Vec<[u8; 4]>,
}

impl VolumeData3D {
    pub fn new(
        dims: [usize; 3],
        bounds_min: [f32; 3],
        bounds_max: [f32; 3],
        voxels: Vec<[u8; 4]>,
    ) -> Self {
        debug_assert_eq!(voxels.len(), dims[0] * dims[1] * dims[2]);
        Self {
            dims,
            bounds_min,
            bounds_max,
            voxels,
        }
    }

    #[inline]
    pub fn get_voxel(&self, ix: usize, iy: usize, iz: usize) -> [u8; 4] {
        let [nx, ny, nz] = self.dims;
        if ix >= nx || iy >= ny || iz >= nz {
            return [0, 0, 0, 0];
        }
        self.voxels[iz * (ny * nx) + iy * nx + ix]
    }

    /// Trilinearly samples `[R, G, B, density]` at world position `pos`.
    pub fn sample_trilinear(&self, pos: [f32; 3]) -> [u8; 4] {
        let [nx, ny, nz] = self.dims;
        if nx == 0 || ny == 0 || nz == 0 {
            return [0, 0, 0, 0];
        }
        for i in 0..3 {
            if pos[i] < self.bounds_min[i] || pos[i] > self.bounds_max[i] {
                return [0, 0, 0, 0];
            }
        }

        let map_coord = |p: f32, mn: f32, mx: f32, n: usize| -> (usize, usize, f32) {
            if n <= 1 || (mx - mn).abs() < 1e-8 {
                return (0, 0, 0.0);
            }
            let norm = ((p - mn) / (mx - mn)).clamp(0.0, 1.0) * (n - 1) as f32;
            let i0 = (norm.floor() as usize).min(n - 1);
            let i1 = (i0 + 1).min(n - 1);
            (i0, i1, norm - i0 as f32)
        };

        let (x0, x1, tx) = map_coord(pos[0], self.bounds_min[0], self.bounds_max[0], nx);
        let (y0, y1, ty) = map_coord(pos[1], self.bounds_min[1], self.bounds_max[1], ny);
        let (z0, z1, tz) = map_coord(pos[2], self.bounds_min[2], self.bounds_max[2], nz);

        let c000 = self.get_voxel(x0, y0, z0);
        let c100 = self.get_voxel(x1, y0, z0);
        let c010 = self.get_voxel(x0, y1, z0);
        let c110 = self.get_voxel(x1, y1, z0);
        let c001 = self.get_voxel(x0, y0, z1);
        let c101 = self.get_voxel(x1, y0, z1);
        let c011 = self.get_voxel(x0, y1, z1);
        let c111 = self.get_voxel(x1, y1, z1);

        let weights = [
            (1.0 - tx) * (1.0 - ty) * (1.0 - tz),
            tx * (1.0 - ty) * (1.0 - tz),
            (1.0 - tx) * ty * (1.0 - tz),
            tx * ty * (1.0 - tz),
            (1.0 - tx) * (1.0 - ty) * tz,
            tx * (1.0 - ty) * tz,
            (1.0 - tx) * ty * tz,
            tx * ty * tz,
        ];
        let samples = [c000, c100, c010, c110, c001, c101, c011, c111];

        let mut acc_rgb = [0.0_f32; 3];
        let mut acc_a = 0.0_f32;
        let mut fg_weight = 0.0_f32;
        for (s, &w) in samples.iter().zip(weights.iter()) {
            let a = s[3] as f32;
            acc_a += w * a;
            if s[3] > 0 {
                let aw = w * (a / 255.0);
                acc_rgb[0] += aw * s[0] as f32;
                acc_rgb[1] += aw * s[1] as f32;
                acc_rgb[2] += aw * s[2] as f32;
                fg_weight += aw;
            }
        }

        let alpha = acc_a.round().clamp(0.0, 255.0) as u8;
        if alpha < 24 || fg_weight <= 1e-5 {
            return [0, 0, 0, 0];
        }
        [
            (acc_rgb[0] / fg_weight).round().clamp(0.0, 255.0) as u8,
            (acc_rgb[1] / fg_weight).round().clamp(0.0, 255.0) as u8,
            (acc_rgb[2] / fg_weight).round().clamp(0.0, 255.0) as u8,
            alpha,
        ]
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct LoadedModel3D {
    pub name: String,
    pub point_cloud_path: Option<String>,
    pub mesh_path: Option<String>,
    pub points: Vec<Point3D>,
    pub mesh_vertices: Vec<Point3D>,
    pub mesh_triangles: Vec<[u32; 3]>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub center: [f32; 3],
    pub radius: f32,
    /// True when `mesh_triangles` form a closed outward-oriented CCW manifold (enables backface culling).
    pub closed_surface: bool,
    /// Optional 3D tomographic density/color volume for multi-slice internal inspection.
    pub volume: Option<VolumeData3D>,
}

impl LoadedModel3D {
    pub fn from_parts(
        name: String,
        point_cloud_path: Option<String>,
        mesh_path: Option<String>,
        points: Vec<Point3D>,
        mesh_vertices: Vec<Point3D>,
        mesh_triangles: Vec<[u32; 3]>,
    ) -> Self {
        let mut bmin = [f32::INFINITY; 3];
        let mut bmax = [f32::NEG_INFINITY; 3];
        let mut any = false;

        for p in points.iter().chain(mesh_vertices.iter()) {
            any = true;
            for i in 0..3 {
                bmin[i] = bmin[i].min(p.pos[i]);
                bmax[i] = bmax[i].max(p.pos[i]);
            }
        }

        let (bounds_min, bounds_max, center, radius) = if any {
            let c = [
                (bmin[0] + bmax[0]) * 0.5,
                (bmin[1] + bmax[1]) * 0.5,
                (bmin[2] + bmax[2]) * 0.5,
            ];
            let dx = bmax[0] - bmin[0];
            let dy = bmax[1] - bmin[1];
            let dz = bmax[2] - bmin[2];
            let r = ((dx * dx + dy * dy + dz * dz).sqrt() * 0.5).max(0.001);
            (bmin, bmax, c, r)
        } else {
            ([0.0; 3], [0.0; 3], [0.0; 3], 1.0)
        };

        Self {
            name,
            point_cloud_path,
            mesh_path,
            points,
            mesh_vertices,
            mesh_triangles,
            bounds_min,
            bounds_max,
            center,
            radius,
            closed_surface: false,
            volume: None,
        }
    }

    pub fn with_closed_surface(mut self, closed: bool) -> Self {
        self.closed_surface = closed;
        self
    }

    pub fn with_volume(mut self, volume: Option<VolumeData3D>) -> Self {
        self.volume = volume;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlyFormat {
    Ascii,
    BinaryLittleEndian,
}

#[derive(Debug, Clone)]
struct VertexProp {
    name: String,
    ty: String,
}

/// Writes vertices (with RGB colors) and optional triangle faces to a standard ASCII PLY file.
pub fn write_ascii_ply(
    path: &Path,
    vertices: &[Point3D],
    triangles: &[[u32; 3]],
) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            AppError::StorageError(format!("Cannot create directory '{}': {e}", parent.display()))
        })?;
    }
    let file = File::create(path).map_err(|e| {
        AppError::StorageError(format!("Cannot create PLY '{}': {e}", path.display()))
    })?;
    let mut out = BufWriter::new(file);

    let map_io =
        |e: std::io::Error| AppError::StorageError(format!("Failed writing PLY file: {e}"));

    writeln!(out, "ply").map_err(map_io)?;
    writeln!(out, "format ascii 1.0").map_err(map_io)?;
    writeln!(out, "element vertex {}", vertices.len()).map_err(map_io)?;
    writeln!(out, "property float x").map_err(map_io)?;
    writeln!(out, "property float y").map_err(map_io)?;
    writeln!(out, "property float z").map_err(map_io)?;
    writeln!(out, "property uchar red").map_err(map_io)?;
    writeln!(out, "property uchar green").map_err(map_io)?;
    writeln!(out, "property uchar blue").map_err(map_io)?;
    if !triangles.is_empty() {
        writeln!(out, "element face {}", triangles.len()).map_err(map_io)?;
        writeln!(out, "property list uchar int vertex_indices").map_err(map_io)?;
    }
    writeln!(out, "end_header").map_err(map_io)?;

    for v in vertices {
        writeln!(
            out,
            "{:.6} {:.6} {:.6} {} {} {}",
            v.pos[0], v.pos[1], v.pos[2], v.color[0], v.color[1], v.color[2]
        )
        .map_err(map_io)?;
    }
    for tri in triangles {
        writeln!(out, "3 {} {} {}", tri[0], tri[1], tri[2]).map_err(map_io)?;
    }
    out.flush().map_err(map_io)?;
    Ok(())
}

/// Loads ASCII or binary_little_endian PLY files containing vertices (xyz + optional rgb)
/// and optional triangle faces.
pub fn load_ply_file(path: &Path) -> Result<(Vec<Point3D>, Vec<[u32; 3]>), AppError> {
    let file = File::open(path).map_err(|e| {
        AppError::MissingModelFile(format!("Cannot open '{}': {e}", path.display()))
    })?;
    let mut reader = BufReader::new(file);

    let mut format = PlyFormat::Ascii;
    let mut vertex_count: usize = 0;
    let mut face_count: usize = 0;
    let mut in_vertex = false;
    let mut in_face = false;
    let mut vertex_props: Vec<VertexProp> = Vec::new();
    let mut face_count_ty = "uchar".to_string();
    let mut face_idx_ty = "int".to_string();

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| {
            AppError::MissingModelFile(format!("Failed reading PLY header: {e}"))
        })?;
        if n == 0 {
            return Err(AppError::MissingModelFile("Unexpected EOF in PLY header".into()));
        }
        let trimmed = line.trim();
        if trimmed == "end_header" {
            break;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match parts[0] {
            "format" if parts.len() >= 2 => {
                format = match parts[1] {
                    "ascii" => PlyFormat::Ascii,
                    "binary_little_endian" => PlyFormat::BinaryLittleEndian,
                    other => {
                        return Err(AppError::MissingModelFile(format!(
                            "Unsupported PLY format '{other}'"
                        )));
                    }
                };
            }
            "element" if parts.len() >= 3 => {
                in_vertex = parts[1] == "vertex";
                in_face = parts[1] == "face";
                if in_vertex {
                    vertex_count = parts[2].parse().unwrap_or(0);
                } else if in_face {
                    face_count = parts[2].parse().unwrap_or(0);
                }
            }
            "property" => {
                if in_vertex && parts.len() >= 3 && parts[1] != "list" {
                    vertex_props.push(VertexProp {
                        ty: parts[1].to_string(),
                        name: parts[2].to_string(),
                    });
                } else if in_face && parts.len() >= 5 && parts[1] == "list" {
                    face_count_ty = parts[2].to_string();
                    face_idx_ty = parts[3].to_string();
                }
            }
            _ => {}
        }
    }

    match format {
        PlyFormat::Ascii => read_ascii_ply(reader, vertex_count, face_count, &vertex_props),
        PlyFormat::BinaryLittleEndian => read_binary_le_ply(
            reader,
            vertex_count,
            face_count,
            &vertex_props,
            &face_count_ty,
            &face_idx_ty,
        ),
    }
}

fn read_ascii_ply<R: BufRead>(
    mut reader: R,
    vertex_count: usize,
    face_count: usize,
    props: &[VertexProp],
) -> Result<(Vec<Point3D>, Vec<[u32; 3]>), AppError> {
    let idx_of = |name: &str| props.iter().position(|p| p.name == name);
    let ix = idx_of("x").ok_or_else(|| AppError::MissingModelFile("PLY missing x".into()))?;
    let iy = idx_of("y").ok_or_else(|| AppError::MissingModelFile("PLY missing y".into()))?;
    let iz = idx_of("z").ok_or_else(|| AppError::MissingModelFile("PLY missing z".into()))?;
    let ir = idx_of("red").or_else(|| idx_of("r"));
    let ig = idx_of("green").or_else(|| idx_of("g"));
    let ib = idx_of("blue").or_else(|| idx_of("b"));

    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| AppError::MissingModelFile(format!("Failed reading vertex: {e}")))?;
        let vals: Vec<&str> = line.split_whitespace().collect();
        if vals.len() <= ix.max(iy).max(iz) {
            continue;
        }
        let x: f32 = vals[ix].parse().unwrap_or(0.0);
        let y: f32 = vals[iy].parse().unwrap_or(0.0);
        let z: f32 = vals[iz].parse().unwrap_or(0.0);
        let r = parse_color_token(ir.and_then(|i| vals.get(i).copied()));
        let g = parse_color_token(ig.and_then(|i| vals.get(i).copied()));
        let b = parse_color_token(ib.and_then(|i| vals.get(i).copied()));
        vertices.push(Point3D {
            pos: [x, y, z],
            color: [r, g, b],
        });
    }

    let mut triangles = Vec::with_capacity(face_count);
    for _ in 0..face_count {
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| AppError::MissingModelFile(format!("Failed reading face: {e}")))?;
        let vals: Vec<&str> = line.split_whitespace().collect();
        if vals.len() < 4 {
            continue;
        }
        let n: usize = vals[0].parse().unwrap_or(0);
        if n >= 3 && vals.len() >= 1 + n {
            let v0: u32 = vals[1].parse().unwrap_or(0);
            for k in 1..(n - 1) {
                let v1: u32 = vals[1 + k].parse().unwrap_or(0);
                let v2: u32 = vals[2 + k].parse().unwrap_or(0);
                triangles.push([v0, v1, v2]);
            }
        }
    }

    Ok((vertices, triangles))
}

fn read_binary_le_ply<R: Read>(
    mut reader: R,
    vertex_count: usize,
    face_count: usize,
    props: &[VertexProp],
    face_count_ty: &str,
    face_idx_ty: &str,
) -> Result<(Vec<Point3D>, Vec<[u32; 3]>), AppError> {
    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut z = 0.0f32;
        let mut r = 160u8;
        let mut g = 180u8;
        let mut b = 210u8;

        for prop in props {
            let val = read_scalar_le(&mut reader, &prop.ty)?;
            match prop.name.as_str() {
                "x" => x = val as f32,
                "y" => y = val as f32,
                "z" => z = val as f32,
                "red" | "r" => r = scalar_to_u8(val, &prop.ty),
                "green" | "g" => g = scalar_to_u8(val, &prop.ty),
                "blue" | "b" => b = scalar_to_u8(val, &prop.ty),
                _ => {}
            }
        }
        vertices.push(Point3D {
            pos: [x, y, z],
            color: [r, g, b],
        });
    }

    let mut triangles = Vec::with_capacity(face_count);
    for _ in 0..face_count {
        let n = read_scalar_le(&mut reader, face_count_ty)? as usize;
        let mut indices = Vec::with_capacity(n);
        for _ in 0..n {
            let idx = read_scalar_le(&mut reader, face_idx_ty)? as u32;
            indices.push(idx);
        }
        if indices.len() >= 3 {
            let v0 = indices[0];
            for k in 1..(indices.len() - 1) {
                triangles.push([v0, indices[k], indices[k + 1]]);
            }
        }
    }

    Ok((vertices, triangles))
}

fn parse_color_token(tok: Option<&str>) -> u8 {
    let Some(s) = tok else {
        return 175;
    };
    if let Ok(v) = s.parse::<u8>() {
        return v;
    }
    if let Ok(f) = s.parse::<f32>() {
        return if f <= 1.0 {
            (f.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            f.clamp(0.0, 255.0).round() as u8
        };
    }
    175
}

fn scalar_to_u8(val: f64, ty: &str) -> u8 {
    if matches!(ty, "float" | "float32" | "double" | "float64") && val <= 1.0 {
        (val.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        val.clamp(0.0, 255.0).round() as u8
    }
}

fn read_scalar_le<R: Read>(reader: &mut R, ty: &str) -> Result<f64, AppError> {
    let map_err = |e: std::io::Error| AppError::MissingModelFile(format!("Binary PLY read error: {e}"));
    match ty {
        "char" | "int8" => {
            let mut b = [0u8; 1];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(b[0] as i8 as f64)
        }
        "uchar" | "uint8" => {
            let mut b = [0u8; 1];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(b[0] as f64)
        }
        "short" | "int16" => {
            let mut b = [0u8; 2];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(i16::from_le_bytes(b) as f64)
        }
        "ushort" | "uint16" => {
            let mut b = [0u8; 2];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(u16::from_le_bytes(b) as f64)
        }
        "int" | "int32" => {
            let mut b = [0u8; 4];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(i32::from_le_bytes(b) as f64)
        }
        "uint" | "uint32" => {
            let mut b = [0u8; 4];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(u32::from_le_bytes(b) as f64)
        }
        "float" | "float32" => {
            let mut b = [0u8; 4];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(f32::from_le_bytes(b) as f64)
        }
        "double" | "float64" => {
            let mut b = [0u8; 8];
            reader.read_exact(&mut b).map_err(map_err)?;
            Ok(f64::from_le_bytes(b))
        }
        other => Err(AppError::MissingModelFile(format!(
            "Unsupported PLY scalar type '{other}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn loads_ascii_ply_mesh() {
        let tmp = std::env::temp_dir().join("scanner_studio_test_mesh.ply");
        let content = "\
ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 1
property list uchar int vertex_indices
end_header
0 0 0 255 0 0
1 0 0 0 255 0
0 1 0 0 0 255
3 0 1 2
";
        fs::write(&tmp, content).unwrap();
        let (verts, tris) = load_ply_file(&tmp).expect("should load ascii ply");
        let _ = fs::remove_file(&tmp);

        assert_eq!(verts.len(), 3);
        assert_eq!(tris.len(), 1);
        assert_eq!(tris[0], [0, 1, 2]);
        assert_eq!(verts[0].color, [255, 0, 0]);
    }

    #[test]
    fn writes_and_reloads_ascii_ply_roundtrip() {
        let tmp = std::env::temp_dir().join("scanner_studio_roundtrip.ply");
        let verts = vec![
            Point3D {
                pos: [-0.5, 0.0, 0.25],
                color: [240, 80, 60],
            },
            Point3D {
                pos: [0.5, 0.0, 0.25],
                color: [60, 200, 120],
            },
            Point3D {
                pos: [0.0, 0.75, -0.25],
                color: [70, 130, 240],
            },
        ];
        let tris = vec![[0, 1, 2]];
        write_ascii_ply(&tmp, &verts, &tris).expect("write ascii ply");
        let (loaded_v, loaded_t) = load_ply_file(&tmp).expect("reload ascii ply");
        let _ = fs::remove_file(&tmp);

        assert_eq!(loaded_v.len(), 3);
        assert_eq!(loaded_t, tris);
        assert_eq!(loaded_v[1].color, [60, 200, 120]);
        assert!((loaded_v[2].pos[1] - 0.75).abs() < 1e-4);
    }

    #[test]
    fn loads_real_open3d_scan_004_ply_if_present() {
        let pc = Path::new("data/scans/scan_004/pointcloud/cloud_clean.ply");
        let mesh = Path::new("data/scans/scan_004/mesh/model.ply");
        if pc.is_file() {
            let (pts, _) = load_ply_file(pc).expect("should load Open3D binary pointcloud PLY");
            assert!(!pts.is_empty());
        }
        if mesh.is_file() {
            let (verts, tris) = load_ply_file(mesh).expect("should load Open3D binary mesh PLY");
            assert!(!verts.is_empty());
            assert!(!tris.is_empty());
        }
    }
}
