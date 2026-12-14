use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use crate::core::error::AppError;

#[derive(Debug, Clone)]
pub struct Point3D {
    pub pos: [f32; 3],
    pub color: [u8; 3],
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
        }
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
