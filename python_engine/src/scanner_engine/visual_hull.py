"""Silhouette-based Visual Hull 3D reconstruction for fixed-camera single-axis turntable scans.

Physical model:
- A fixed USB webcam observes an object rotating around a single vertical axis (+Y in 3D).
- Using known/commanded motor yaw angles, this is equivalent to a virtual camera orbiting
  around a stationary object at constant distance R and elevation phi.
- Each view's binary segmentation mask carves a 3D voxel grid; surviving voxels form the
  object's visual hull (outer silhouette envelope).

Documented limitations:
1. Silhouette visual hull cannot recover hidden concavities (e.g. hollow interiors or deep bowls).
2. Because only horizontal side views are captured (no top/bottom camera tilt), the top and
   bottom surfaces are approximate flat/envelope caps bounded by side silhouettes.
3. Metric accuracy requires intrinsic camera calibration and measured camera-to-axis distance;
   with nominal defaults, the reconstructed geometry is proportional rather than metric.
"""

from __future__ import annotations

import json
import math
import shutil
import tempfile
import time
from pathlib import Path
from typing import Any, Callable

import cv2
import numpy as np

from scanner_engine.calibration import (
    CameraCalibration,
    default_calibration,
    estimate_turntable_axis_from_masks,
    load_calibration,
    save_calibration,
)
from scanner_engine.object_segmenter import ObjectSegmenter, save_mask_png
from scanner_engine.scan_manager import validate_turntable_dataset


def compute_virtual_camera_pose(
    yaw_deg: float,
    camera_distance_m: float,
    elevation_deg: float = 0.0,
    rotation_direction: int = 1,
    target_y: float = 0.0,
) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Computes OpenCV virtual camera extrinsics (R, t, C_world) for a turntable yaw angle.

    World coordinate system: +Y up (vertical rotation axis), +X right, +Z toward angle 0° camera.
    OpenCV camera frame: +X right, +Y down, +Z forward (looking toward the rotation axis).
    """
    psi = math.radians(float(yaw_deg) * (1.0 if rotation_direction >= 0 else -1.0))
    phi = math.radians(float(elevation_deg))
    r = max(0.05, float(camera_distance_m))

    cam_center = np.array(
        [
            r * math.cos(phi) * math.sin(psi),
            target_y + r * math.sin(phi),
            r * math.cos(phi) * math.cos(psi),
        ],
        dtype=np.float64,
    )
    target = np.array([0.0, target_y, 0.0], dtype=np.float64)

    z_cam = target - cam_center
    z_cam /= max(float(np.linalg.norm(z_cam)), 1e-9)

    world_up = np.array([0.0, 1.0, 0.0], dtype=np.float64)
    x_cam = np.cross(z_cam, world_up)
    x_norm = float(np.linalg.norm(x_cam))
    if x_norm < 1e-6:
        x_cam = np.array([1.0, 0.0, 0.0], dtype=np.float64)
    else:
        x_cam /= x_norm

    y_cam = np.cross(z_cam, x_cam)
    y_cam /= max(float(np.linalg.norm(y_cam)), 1e-9)

    rot = np.vstack([x_cam, y_cam, z_cam])  # 3x3 world -> camera
    trans = -rot @ cam_center
    return rot, trans, cam_center


def _estimate_bounding_volume(
    masks: list[np.ndarray],
    calib: CameraCalibration,
    axis_u: float,
    center_v: float,
) -> tuple[float, float, float]:
    """Estimates object (half_radius_xz, y_min, y_max) in world units from silhouettes."""
    max_du = 0.08
    min_dv = -0.10
    max_dv = 0.10

    for mask in masks:
        h, w = mask.shape[:2]
        ys, xs = np.nonzero(mask > 127)
        if len(xs) < 16:
            continue
        x0, x1 = float(xs.min()), float(xs.max())
        y0, y1 = float(ys.min()), float(ys.max())
        axis_px = axis_u * w
        center_y_px = center_v * h
        du_px = max(abs(x0 - axis_px), abs(x1 - axis_px))
        max_du = max(max_du, du_px / max(calib.fx, 1.0))
        # Image y increases downward while world Y increases upward.
        top_world_ratio = (center_y_px - y0) / max(calib.fy, 1.0)
        bot_world_ratio = (center_y_px - y1) / max(calib.fy, 1.0)
        max_dv = max(max_dv, top_world_ratio)
        min_dv = min(min_dv, bot_world_ratio)

    dist = calib.camera_distance_m
    half_r = max(0.02, min(dist * 0.65, max_du * dist * 1.18))
    y_max = max(0.02, min(dist * 0.70, max_dv * dist * 1.15))
    y_min = min(-0.02, max(-dist * 0.70, min_dv * dist * 1.15))
    return half_r, y_min, y_max


def _extract_voxel_surface_mesh(
    occ: np.ndarray,
    xs: np.ndarray,
    ys: np.ndarray,
    zs: np.ndarray,
    dx: float,
    dy: float,
    dz: float,
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Extracts a clean watertight triangle mesh from the outer faces of an occupied voxel grid.

    Returns (vertices_Nx3, triangles_Mx3, surface_centers_Kx3, surface_normals_Kx3).
    """
    nx, ny, nz = occ.shape
    padded = np.pad(occ, 1, mode="constant", constant_values=False)

    # 6 face directions: (axis_shift, normal, 4 local corner offsets in CCW order from outside)
    hx, hy, hz = 0.5 * dx, 0.5 * dy, 0.5 * dz
    face_specs = [
        # +X
        (
            padded[2:, 1:-1, 1:-1],
            (1.0, 0.0, 0.0),
            [(hx, -hy, -hz), (hx, hy, -hz), (hx, hy, hz), (hx, -hy, hz)],
        ),
        # -X
        (
            padded[:-2, 1:-1, 1:-1],
            (-1.0, 0.0, 0.0),
            [(-hx, -hy, hz), (-hx, hy, hz), (-hx, hy, -hz), (-hx, -hy, -hz)],
        ),
        # +Y
        (
            padded[1:-1, 2:, 1:-1],
            (0.0, 1.0, 0.0),
            [(-hx, hy, -hz), (-hx, hy, hz), (hx, hy, hz), (hx, hy, -hz)],
        ),
        # -Y
        (
            padded[1:-1, :-2, 1:-1],
            (0.0, -1.0, 0.0),
            [(-hx, -hy, hz), (-hx, -hy, -hz), (hx, -hy, -hz), (hx, -hy, hz)],
        ),
        # +Z
        (
            padded[1:-1, 1:-1, 2:],
            (0.0, 0.0, 1.0),
            [(-hx, -hy, hz), (hx, -hy, hz), (hx, hy, hz), (-hx, hy, hz)],
        ),
        # -Z
        (
            padded[1:-1, 1:-1, :-2],
            (0.0, 0.0, -1.0),
            [(hx, -hy, -hz), (-hx, -hy, -hz), (-hx, hy, -hz), (hx, hy, -hz)],
        ),
    ]

    # Map integer grid vertex coordinates (ix, iy, iz) -> unique vertex index
    vert_map: dict[tuple[int, int, int], int] = {}
    verts_list: list[tuple[float, float, float]] = []
    tris_list: list[tuple[int, int, int]] = []

    corner_grid_offsets = [
        [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)],  # +X
        [(0, 0, 1), (0, 1, 1), (0, 1, 0), (0, 0, 0)],  # -X
        [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)],  # +Y
        [(0, 0, 1), (0, 0, 0), (1, 0, 0), (1, 0, 1)],  # -Y
        [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)],  # +Z
        [(1, 0, 0), (0, 0, 0), (0, 1, 0), (1, 1, 0)],  # -Z
    ]

    x_edges = np.concatenate([xs - hx, [xs[-1] + hx]])
    y_edges = np.concatenate([ys - hy, [ys[-1] + hy]])
    z_edges = np.concatenate([zs - hz, [zs[-1] + hz]])

    def get_vert(gx: int, gy: int, gz: int) -> int:
        key = (gx, gy, gz)
        idx = vert_map.get(key)
        if idx is None:
            idx = len(verts_list)
            vert_map[key] = idx
            verts_list.append((float(x_edges[gx]), float(y_edges[gy]), float(z_edges[gz])))
        return idx

    surface_mask = np.zeros_like(occ, dtype=bool)
    normal_accum = np.zeros((nx, ny, nz, 3), dtype=np.float32)

    for (neighbor_occ, normal, _), g_offs in zip(face_specs, corner_grid_offsets):
        exposed = occ & (~neighbor_occ)
        surface_mask |= exposed
        normal_accum[exposed] += np.array(normal, dtype=np.float32)
        idxs = np.argwhere(exposed)
        for ix, iy, iz in idxs:
            ix_i, iy_i, iz_i = int(ix), int(iy), int(iz)
            v0 = get_vert(ix_i + g_offs[0][0], iy_i + g_offs[0][1], iz_i + g_offs[0][2])
            v1 = get_vert(ix_i + g_offs[1][0], iy_i + g_offs[1][1], iz_i + g_offs[1][2])
            v2 = get_vert(ix_i + g_offs[2][0], iy_i + g_offs[2][1], iz_i + g_offs[2][2])
            v3 = get_vert(ix_i + g_offs[3][0], iy_i + g_offs[3][1], iz_i + g_offs[3][2])
            tris_list.append((v0, v1, v2))
            tris_list.append((v0, v2, v3))

    s_idxs = np.argwhere(surface_mask)
    surface_centers = np.column_stack([xs[s_idxs[:, 0]], ys[s_idxs[:, 1]], zs[s_idxs[:, 2]]])
    s_normals = normal_accum[s_idxs[:, 0], s_idxs[:, 1], s_idxs[:, 2]]
    norms = np.linalg.norm(s_normals, axis=1, keepdims=True)
    s_normals = np.divide(s_normals, np.maximum(norms, 1e-6))

    return (
        np.asarray(verts_list, dtype=np.float64),
        np.asarray(tris_list, dtype=np.int32),
        surface_centers.astype(np.float64),
        s_normals.astype(np.float64),
    )


def _sample_colors_from_views(
    points: np.ndarray,
    normals: np.ndarray,
    views: list[dict[str, Any]],
    fx: float,
    fy: float,
    cx_eff: float,
    cy_eff: float,
) -> np.ndarray:
    """Samples per-vertex RGB colors in [0, 1] from the best-facing captured camera view."""
    n_pts = len(points)
    if n_pts == 0 or not views:
        return np.full((n_pts, 3), 0.72, dtype=np.float64)

    best_score = np.full(n_pts, -2.0, dtype=np.float64)
    colors = np.full((n_pts, 3), 0.72, dtype=np.float64)

    for v in views:
        rot: np.ndarray = v["R"]
        trans: np.ndarray = v["t"]
        cam_c: np.ndarray = v["C"]
        img_rgb: np.ndarray = v["rgb"]
        mask: np.ndarray = v["mask"]
        h, w = img_rgb.shape[:2]

        # Direction from point toward camera center
        to_cam = cam_c[None, :] - points
        to_cam_norm = np.linalg.norm(to_cam, axis=1, keepdims=True)
        to_cam_unit = to_cam / np.maximum(to_cam_norm, 1e-6)
        facing = np.sum(normals * to_cam_unit, axis=1)

        pc = points @ rot.T + trans[None, :]
        z = pc[:, 2]
        valid = z > 1e-4
        u = np.round((pc[:, 0] / np.where(valid, z, 1.0)) * fx + cx_eff).astype(np.int32)
        vv = np.round((pc[:, 1] / np.where(valid, z, 1.0)) * fy + cy_eff).astype(np.int32)

        in_bounds = valid & (u >= 0) & (u < w) & (vv >= 0) & (vv < h)
        if not np.any(in_bounds):
            continue

        idx_in = np.nonzero(in_bounds)[0]
        ui = u[idx_in]
        vi = vv[idx_in]
        inside_mask = mask[vi, ui] > 127
        idx_fg = idx_in[inside_mask]
        if len(idx_fg) == 0:
            continue

        sc = facing[idx_fg]
        better = sc > best_score[idx_fg]
        upd = idx_fg[better]
        if len(upd) == 0:
            continue
        best_score[upd] = facing[upd]
        colors[upd] = img_rgb[vv[upd], u[upd]].astype(np.float64) / 255.0

    return colors


def reconstruct_visual_hull(
    scan_dir: str | Path,
    scan_id: str,
    voxel_resolution: int = 84,
    emit_progress: Callable[[int, str, str, float | None, int | None, int | None], None] | None = None,
    check_cancelled: Callable[[], None] | None = None,
) -> dict[str, Any]:
    """Runs calibrated silhouette-based visual hull 3D reconstruction on a turntable scan dataset."""
    import open3d as o3d

    t0 = time.monotonic()
    root = Path(scan_dir)

    def progress(
        idx: int,
        name: str,
        msg: str,
        prog: float | None,
        registered_images: int | None = None,
        total_images: int | None = None,
    ) -> None:
        if emit_progress is not None:
            emit_progress(idx, name, msg, prog, registered_images, total_images)

    def maybe_cancel() -> None:
        if check_cancelled is not None:
            check_cancelled()

    # Stage 1: Validate dataset & generate missing masks if needed
    progress(1, "Dataset Validation", "Checking captured images, angles, and masks...", 0.08)
    validation = validate_turntable_dataset(root)
    maybe_cancel()

    raw_views: list[dict[str, Any]] = validation["views"]
    warnings: list[str] = list(validation["warnings"])
    if len(raw_views) < 4:
        raise RuntimeError(
            f"Visual hull reconstruction requires at least 4 angular views (found {len(raw_views)})."
        )

    # Load images & masks (auto-generate fallback masks only if masks directory was empty/incomplete)
    segmenter = ObjectSegmenter()
    masks_dir = root / "masks"
    masks_dir.mkdir(parents=True, exist_ok=True)

    loaded_views: list[dict[str, Any]] = []
    first_shape: tuple[int, int] | None = None

    progress(
        2,
        "Silhouette Loading",
        f"Loading {len(raw_views)} views and silhouette masks...",
        0.18,
        total_images=len(raw_views),
    )
    for item in raw_views:
        maybe_cancel()
        img_bgr = cv2.imread(item["image_path"])
        if img_bgr is None or img_bgr.size == 0:
            continue
        h, w = img_bgr.shape[:2]
        if first_shape is None:
            first_shape = (h, w)
        elif (h, w) != first_shape:
            img_bgr = cv2.resize(img_bgr, (first_shape[1], first_shape[0]))
            h, w = first_shape

        mask: np.ndarray | None = None
        if item.get("mask_path") and Path(item["mask_path"]).is_file():
            m = cv2.imread(item["mask_path"], cv2.IMREAD_GRAYSCALE)
            if m is not None and m.size > 0:
                if m.shape[:2] != (h, w):
                    m = cv2.resize(m, (w, h), interpolation=cv2.INTER_NEAREST)
                mask = ((m > 127).astype(np.uint8)) * 255

        if mask is None:
            meta_rec = item.get("metadata") or {}
            roi = meta_rec.get("target_bbox") if isinstance(meta_rec, dict) else None
            seg = segmenter.segment(img_bgr, roi_bbox=roi)
            if not seg.valid:
                warnings.append(
                    f"Skipping view at {item['angle_deg']:.1f}°: invalid segmentation mask."
                )
                continue
            mask = seg.mask
            save_mask_png(mask, masks_dir / f"{Path(item['image_path']).stem}.png")

        loaded_views.append(
            {
                "angle_deg": float(item["angle_deg"]),
                "rgb": cv2.cvtColor(img_bgr, cv2.COLOR_BGR2RGB),
                "mask": mask,
            }
        )

    if len(loaded_views) < 4 or first_shape is None:
        raise RuntimeError(
            f"Only {len(loaded_views)} view(s) have valid segmentation masks; at least 4 are required for visual hull reconstruction."
        )

    img_h, img_w = first_shape

    # Stage 3: Load or initialize camera calibration & estimate vertical rotation axis
    progress(
        3,
        "Camera & Axis Calibration",
        "Loading camera calibration and computing virtual camera poses...",
        0.30,
        registered_images=len(loaded_views),
        total_images=len(raw_views),
    )
    calib_path = root / "metadata" / "camera_calibration.json"
    calib = load_calibration(calib_path)
    if calib is None:
        calib = default_calibration(width=img_w, height=img_h)
        warnings.append(
            "Using nominal uncalibrated camera intrinsics (60° FOV, 0.45 m distance); "
            "output geometry is approximate and not metrically calibrated."
        )
    else:
        calib = calib.scaled_for_size(img_w, img_h)
        if not calib.calibrated:
            warnings.append(
                "Camera intrinsics are nominal (not chessboard-calibrated); output scale is approximate."
            )

    axis_u, center_v, base_v = estimate_turntable_axis_from_masks([v["mask"] for v in loaded_views])
    if not calib.calibrated:
        calib.rotation_axis_u = axis_u
        calib.turntable_base_v = base_v
    save_calibration(calib, calib_path)

    # Effective principal point aligned to the turntable rotation axis and object center height
    cx_eff = calib.rotation_axis_u * img_w
    cy_eff = center_v * img_h

    for v in loaded_views:
        rot, trans, cam_c = compute_virtual_camera_pose(
            yaw_deg=v["angle_deg"],
            camera_distance_m=calib.camera_distance_m,
            elevation_deg=calib.camera_elevation_deg,
            rotation_direction=calib.rotation_direction,
            target_y=0.0,
        )
        v["R"] = rot
        v["t"] = trans
        v["C"] = cam_c

    # Stage 4: Voxel Visual Hull Carving
    res = max(32, min(140, int(voxel_resolution)))
    half_r, y_min, y_max = _estimate_bounding_volume(
        [v["mask"] for v in loaded_views], calib, calib.rotation_axis_u, center_v
    )
    xs = np.linspace(-half_r, half_r, res, dtype=np.float64)
    ys = np.linspace(y_min, y_max, res, dtype=np.float64)
    zs = np.linspace(-half_r, half_r, res, dtype=np.float64)
    dx = float(xs[1] - xs[0])
    dy = float(ys[1] - ys[0])
    dz = float(zs[1] - zs[0])

    progress(
        4,
        "Visual Hull Voxel Carving",
        f"Carving {res}x{res}x{res} voxel grid across {len(loaded_views)} views...",
        0.48,
        registered_images=len(loaded_views),
        total_images=len(raw_views),
    )

    gx, gy, gz = np.meshgrid(xs, ys, zs, indexing="ij")
    pts_all = np.column_stack([gx.ravel(), gy.ravel(), gz.ravel()])
    n_voxels = len(pts_all)
    n_views = len(loaded_views)

    # Allow 1 outlier mask tolerance on large scans (>=12 views) to resist single-frame jitter.
    max_misses = 1 if n_views >= 12 else 0
    miss_counts = np.zeros(n_voxels, dtype=np.uint16)
    active_idx = np.arange(n_voxels, dtype=np.int64)

    for v_idx, v in enumerate(loaded_views):
        maybe_cancel()
        if len(active_idx) == 0:
            break
        pts = pts_all[active_idx]
        pc = pts @ v["R"].T + v["t"][None, :]
        z = pc[:, 2]
        valid = z > 1e-4
        u = np.round((pc[:, 0] / np.where(valid, z, 1.0)) * calib.fx + cx_eff).astype(np.int32)
        vv = np.round((pc[:, 1] / np.where(valid, z, 1.0)) * calib.fy + cy_eff).astype(np.int32)

        in_bounds = valid & (u >= 0) & (u < img_w) & (vv >= 0) & (vv < img_h)
        inside = np.zeros(len(active_idx), dtype=bool)
        if np.any(in_bounds):
            mask = v["mask"]
            inside[in_bounds] = mask[vv[in_bounds], u[in_bounds]] > 127

        missed = ~inside
        if np.any(missed):
            miss_counts[active_idx[missed]] += 1
            keep = miss_counts[active_idx] <= max_misses
            active_idx = active_idx[keep]

        if (v_idx + 1) % max(1, n_views // 4) == 0:
            frac = 0.48 + 0.22 * ((v_idx + 1) / float(n_views))
            progress(
                4,
                "Visual Hull Voxel Carving",
                f"Carved {v_idx + 1}/{n_views} views ({len(active_idx)} active voxels)...",
                round(frac, 3),
                registered_images=len(loaded_views),
                total_images=len(raw_views),
            )

    occ = np.zeros(n_voxels, dtype=bool)
    occ[active_idx] = True
    occ_3d = occ.reshape((res, res, res))
    occupied_count = int(np.count_nonzero(occ_3d))

    if occupied_count < 16:
        raise RuntimeError(
            "Visual hull carving produced an empty volume. Verify that segmentation masks "
            "consistently cover the object across all angles and that the object stays centered."
        )

    # Stage 5: Surface Mesh & Point Cloud Extraction + Noise Filtering
    progress(
        5,
        "Surface Mesh & Color Mapping",
        f"Extracting smooth surface mesh from {occupied_count} voxels...",
        0.78,
        registered_images=len(loaded_views),
        total_images=len(raw_views),
    )
    maybe_cancel()

    verts, tris, surf_centers, surf_normals = _extract_voxel_surface_mesh(
        occ_3d, xs, ys, zs, dx, dy, dz
    )

    mesh = o3d.geometry.TriangleMesh()
    mesh.vertices = o3d.utility.Vector3dVector(verts)
    mesh.triangles = o3d.utility.Vector3iVector(tris)
    mesh.remove_duplicated_vertices()
    mesh.remove_degenerate_triangles()
    mesh.remove_duplicated_triangles()

    # Keep the largest connected component to discard isolated floating noise voxels.
    tri_clusters, cluster_n_tris, _ = mesh.cluster_connected_triangles()
    if len(cluster_n_tris) > 1:
        largest_cluster = int(np.argmax(cluster_n_tris))
        remove_mask = np.asarray(tri_clusters) != largest_cluster
        mesh.remove_triangles_by_mask(remove_mask)
        mesh.remove_unreferenced_vertices()

    # Smooth voxel staircase artifacts while preserving overall silhouette volume.
    mesh = mesh.filter_smooth_taubin(number_of_iterations=8)
    mesh.compute_vertex_normals()

    mesh_verts = np.asarray(mesh.vertices, dtype=np.float64)
    mesh_normals = np.asarray(mesh.vertex_normals, dtype=np.float64)
    mesh_colors = _sample_colors_from_views(
        mesh_verts, mesh_normals, loaded_views, calib.fx, calib.fy, cx_eff, cy_eff
    )
    mesh.vertex_colors = o3d.utility.Vector3dVector(mesh_colors)

    pc_colors = _sample_colors_from_views(
        surf_centers, surf_normals, loaded_views, calib.fx, calib.fy, cx_eff, cy_eff
    )
    pcd = o3d.geometry.PointCloud()
    pcd.points = o3d.utility.Vector3dVector(surf_centers)
    pcd.normals = o3d.utility.Vector3dVector(surf_normals)
    pcd.colors = o3d.utility.Vector3dVector(pc_colors)
    if len(pcd.points) >= 25:
        pcd, _ = pcd.remove_statistical_outlier(nb_neighbors=16, std_ratio=2.2)

    # Stage 6: Save outputs via ASCII-safe staging for Windows Open3D C++ compatibility
    progress(
        6,
        "Saving 3D Outputs",
        "Writing PLY point cloud, OBJ mesh, and GLB model...",
        0.92,
        registered_images=len(loaded_views),
        total_images=len(raw_views),
    )
    maybe_cancel()

    recon_dir = root / "reconstruction"
    pc_dir = root / "pointcloud"
    mesh_dir = root / "mesh"
    recon_dir.mkdir(parents=True, exist_ok=True)
    pc_dir.mkdir(parents=True, exist_ok=True)
    mesh_dir.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="scanner_vh_") as tmp_dir:
        tmp = Path(tmp_dir)
        tmp_pc = tmp / "point_cloud.ply"
        tmp_mesh_ply = tmp / "model.ply"
        tmp_mesh_obj = tmp / "model.obj"
        tmp_mesh_glb = tmp / "model.glb"

        o3d.io.write_point_cloud(str(tmp_pc), pcd, write_ascii=False)
        o3d.io.write_triangle_mesh(str(tmp_mesh_ply), mesh, write_ascii=False)
        o3d.io.write_triangle_mesh(str(tmp_mesh_obj), mesh, write_ascii=True)
        glb_ok = bool(o3d.io.write_triangle_mesh(str(tmp_mesh_glb), mesh))

        final_recon_pc = recon_dir / "point_cloud.ply"
        final_pc_clean = pc_dir / "cloud_clean.ply"
        final_mesh_ply = mesh_dir / "model.ply"
        final_mesh_obj = recon_dir / "model.obj"
        final_mesh_obj_compat = mesh_dir / "model.obj"
        final_mesh_glb = recon_dir / "model.glb"

        shutil.copy2(tmp_pc, final_recon_pc)
        shutil.copy2(tmp_pc, final_pc_clean)
        shutil.copy2(tmp_mesh_ply, final_mesh_ply)
        shutil.copy2(tmp_mesh_obj, final_mesh_obj)
        shutil.copy2(tmp_mesh_obj, final_mesh_obj_compat)
        saved_glb: str | None = None
        if glb_ok and tmp_mesh_glb.is_file() and tmp_mesh_glb.stat().st_size > 0:
            shutil.copy2(tmp_mesh_glb, final_mesh_glb)
            saved_glb = str(final_mesh_glb)

    warnings.append(
        "Silhouette visual hull limitation: approximates visible side outer geometry; "
        "hidden concavities and unseen top/bottom surfaces are not directly measured."
    )

    elapsed = round(time.monotonic() - t0, 2)
    report: dict[str, Any] = {
        "scan_id": scan_id,
        "mesh_method": "visual_hull",
        "used_target_masks": True,
        "total_images": len(raw_views),
        "registered_images": len(loaded_views),
        "point_count": len(pcd.points),
        "vertex_count": len(mesh.vertices),
        "triangle_count": len(mesh.triangles),
        "point_cloud_path": str(final_pc_clean),
        "reconstruction_point_cloud_path": str(final_recon_pc),
        "mesh_path": str(final_mesh_ply),
        "mesh_obj_path": str(final_mesh_obj),
        "mesh_glb_path": saved_glb,
        "calibrated": calib.calibrated,
        "elapsed_seconds": elapsed,
        "warnings": warnings,
    }
    (recon_dir / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report
