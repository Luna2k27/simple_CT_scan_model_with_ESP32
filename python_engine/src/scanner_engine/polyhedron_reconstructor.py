"""Multi-view 3D reconstruction of a multicolored polyhedron from 360-degree horizontal rotation.

Designed specifically for lateral-face horizontal rotation around the vertical axis (e.g. a
4-lateral-face cube where top and bottom faces are not scanned), while remaining compatible
with general N-sided multicolored prisms/polyhedra (N >= 3 lateral faces).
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

from scanner_engine.polyhedron_recognizer import PolyhedronRecognizer, classify_color_name
from scanner_engine.reconstruction_engine import validate_scan_dataset


def _match_global_lateral_faces(
    per_view_detections: list[dict[str, Any]],
    lab_match_threshold: float = 24.0,
) -> tuple[list[dict[str, Any]], list[list[dict[str, Any]]]]:
    """Groups detected lateral faces across frames into consistent global color face IDs."""
    weights = np.array([0.35, 1.30, 1.30], dtype=np.float32)
    clusters: list[dict[str, Any]] = []
    view_obs: list[list[dict[str, Any]]] = []

    for det in per_view_detections:
        obs_in_view: list[dict[str, Any]] = []
        used: set[int] = set()
        for face in det["faces"]:
            lab = np.array(face["lab"], dtype=np.float32)
            rgb = np.array(face["rgb"], dtype=np.float32)
            poly = face.get("polygon", [])
            if poly:
                xs = [p[0] for p in poly]
                ys = [p[1] for p in poly]
                w_norm = max(0.01, max(xs) - min(xs))
                h_norm = max(0.01, max(ys) - min(ys))
            else:
                w_norm = math.sqrt(max(float(face["area_ratio"]), 0.01))
                h_norm = w_norm

            best_gid = -1
            best_dist = float("inf")
            for gid, c in enumerate(clusters):
                if gid in used:
                    continue
                center = np.mean(c["labs"], axis=0)
                d = float(np.linalg.norm((lab - center) * weights))
                if d < best_dist:
                    best_dist = d
                    best_gid = gid

            if best_gid >= 0 and best_dist <= lab_match_threshold:
                gid = best_gid
                clusters[gid]["labs"].append(lab)
                clusters[gid]["rgbs"].append(rgb)
                clusters[gid]["areas"].append(float(face["area_ratio"]))
                clusters[gid]["widths"].append(w_norm)
                clusters[gid]["heights"].append(h_norm)
            else:
                gid = len(clusters)
                clusters.append(
                    {
                        "labs": [lab],
                        "rgbs": [rgb],
                        "areas": [float(face["area_ratio"])],
                        "widths": [w_norm],
                        "heights": [h_norm],
                    }
                )
            used.add(gid)
            obs_in_view.append(
                {
                    "global_id": gid,
                    "area_ratio": float(face["area_ratio"]),
                    "centroid_x": float(face["centroid"][0]),
                    "centroid_y": float(face["centroid"][1]),
                    "width_norm": w_norm,
                    "height_norm": h_norm,
                }
            )
        view_obs.append(obs_in_view)

    min_views = 2 if len(per_view_detections) >= 6 else 1
    kept = [gid for gid, c in enumerate(clusters) if len(c["areas"]) >= min_views]
    # If filtering was too strict, keep top clusters sorted by observation count.
    if len(kept) < 3 and len(clusters) >= 3:
        kept = sorted(range(len(clusters)), key=lambda i: len(clusters[i]["areas"]), reverse=True)[
            : max(3, min(8, len(clusters)))
        ]

    remap = {old: new for new, old in enumerate(kept)}
    global_faces: list[dict[str, Any]] = []
    for old_id in kept:
        c = clusters[old_id]
        med_rgb = np.median(np.asarray(c["rgbs"]), axis=0)
        rgb_int = [int(round(med_rgb[0])), int(round(med_rgb[1])), int(round(med_rgb[2]))]
        # Measure width/height from the top-area (most head-on) frames of this face.
        top_idx = np.argsort(c["areas"])[-max(1, len(c["areas"]) // 3) :]
        head_on_w = float(np.median([c["widths"][i] for i in top_idx]))
        head_on_h = float(np.median([c["heights"][i] for i in top_idx]))
        global_faces.append(
            {
                "global_id": remap[old_id],
                "color_name": classify_color_name((rgb_int[0], rgb_int[1], rgb_int[2])),
                "rgb": rgb_int,
                "observations": len(c["areas"]),
                "max_area_ratio": float(max(c["areas"])),
                "mean_area_ratio": float(np.mean(c["areas"])),
                "head_on_width": head_on_w,
                "head_on_height": head_on_h,
            }
        )

    remapped_views: list[list[dict[str, Any]]] = []
    for obs_list in view_obs:
        filtered = [
            {**o, "global_id": remap[o["global_id"]]}
            for o in obs_list
            if o["global_id"] in remap
        ]
        if filtered:
            remapped_views.append(filtered)

    return global_faces, remapped_views


def _order_lateral_faces_around_vertical_axis(
    num_faces: int,
    view_obs: list[list[dict[str, Any]]],
) -> list[int]:
    """Recovers the cyclic left-to-right order of lateral faces around the vertical Y axis."""
    if num_faces <= 2:
        return list(range(num_faces))

    # Build directed adjacency score: directed[a, b] counts how strongly face b appears
    # directly to the right of face a in multi-face views, plus temporal successor transitions.
    directed = np.zeros((num_faces, num_faces), dtype=np.float64)

    for obs in view_obs:
        if len(obs) >= 2:
            ordered_x = sorted(obs, key=lambda o: o["centroid_x"])
            for i in range(len(ordered_x) - 1):
                a = ordered_x[i]["global_id"]
                b = ordered_x[i + 1]["global_id"]
                if a != b:
                    directed[a, b] += 2.0

    prev_dom: int | None = None
    for obs in view_obs:
        dom = max(obs, key=lambda o: o["area_ratio"])["global_id"]
        if prev_dom is not None and prev_dom != dom:
            directed[prev_dom, dom] += 1.0
        prev_dom = dom

    # Greedy Hamiltonian path starting from face 0 choosing highest-score unvisited neighbor.
    order = [0]
    visited = {0}
    while len(order) < num_faces:
        curr = order[-1]
        remaining = [f for f in range(num_faces) if f not in visited]
        best_next = max(
            remaining,
            key=lambda nxt: (directed[curr, nxt] - 0.35 * directed[nxt, curr], directed[curr, nxt]),
        )
        order.append(best_next)
        visited.add(best_next)

    return order


def _build_horizontal_prism_mesh(
    ordered_faces: list[dict[str, Any]],
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Builds a watertight 3D lateral-face polyhedron (prism/cube) around the vertical Y axis.

    Lateral faces are intersected around the horizontal plane using their recovered cyclic order
    and measured widths; top and bottom caps are closed cleanly using the measured vertical aspect
    ratio without requiring top/bottom camera scans.
    """
    n_sides = len(ordered_faces)
    widths = np.array([max(0.05, f["head_on_width"]) for f in ordered_faces], dtype=np.float64)
    heights = np.array([max(0.05, f["head_on_height"]) for f in ordered_faces], dtype=np.float64)

    mean_w = float(np.mean(widths))
    mean_h = float(np.mean(heights))
    aspect_h_over_w = float(np.clip(mean_h / max(mean_w, 1e-4), 0.35, 3.0))

    # Equatorial outward normals for each lateral face in cyclic order around Y axis.
    normals_2d = np.zeros((n_sides, 2), dtype=np.float64)
    offsets_2d = np.zeros(n_sides, dtype=np.float64)
    for idx in range(n_sides):
        theta = (2.0 * math.pi * idx) / float(n_sides)
        normals_2d[idx] = [math.cos(theta), math.sin(theta)]
        # Keep regular proportions when widths are close (e.g. cube), adapting smoothly for rectangular prisms.
        rel = widths[idx] / max(mean_w, 1e-4)
        offsets_2d[idx] = float(np.clip(1.0 + 0.25 * (rel - 1.0), 0.65, 1.45))

    # Intersect adjacent lateral lines n_i · (x, z) = d_i and n_{i+1} · (x, z) = d_{i+1} to get
    # exact 2D horizontal polygon corners.
    ring_xz: list[np.ndarray] = []
    for i in range(n_sides):
        j = (i + 1) % n_sides
        mat = np.vstack([normals_2d[i], normals_2d[j]])
        rhs = np.array([offsets_2d[i], offsets_2d[j]], dtype=np.float64)
        if abs(float(np.linalg.det(mat))) < 1e-6:
            angle = (2.0 * math.pi * (i + 0.5)) / float(n_sides)
            pt = np.array([math.cos(angle), math.sin(angle)], dtype=np.float64)
        else:
            pt = np.linalg.solve(mat, rhs)
        ring_xz.append(pt)

    # Normalize horizontal diameter to ~2.0 units and set vertical half-height from measured aspect ratio.
    ring_arr = np.asarray(ring_xz, dtype=np.float64)
    side_lengths = [
        float(np.linalg.norm(ring_arr[(i + 1) % n_sides] - ring_arr[i])) for i in range(n_sides)
    ]
    avg_side = max(float(np.mean(side_lengths)), 1e-4)
    ring_arr = (ring_arr / avg_side) * 1.6
    half_h = 0.8 * aspect_h_over_w

    mesh_verts: list[list[float]] = []
    mesh_colors: list[list[float]] = []
    mesh_tris: list[list[int]] = []
    pc_pts: list[list[float]] = []
    pc_cols: list[list[float]] = []

    def add_quad(
        p0: np.ndarray,
        p1: np.ndarray,
        p2: np.ndarray,
        p3: np.ndarray,
        color_01: list[float],
        sample_points: bool = True,
    ) -> None:
        base = len(mesh_verts)
        for p in (p0, p1, p2, p3):
            mesh_verts.append([float(p[0]), float(p[1]), float(p[2])])
            mesh_colors.append(color_01)
        mesh_tris.append([base, base + 1, base + 2])
        mesh_tris.append([base, base + 2, base + 3])

        if sample_points:
            for u in np.linspace(0.05, 0.95, 10):
                for v in np.linspace(0.05, 0.95, 10):
                    pt = (
                        (1 - u) * (1 - v) * p0
                        + u * (1 - v) * p1
                        + u * v * p2
                        + (1 - u) * v * p3
                    )
                    pc_pts.append([float(pt[0]), float(pt[1]), float(pt[2])])
                    pc_cols.append(color_01)

    # 1. Build each scanned lateral face with its exact measured RGB color.
    for i in range(n_sides):
        # Face i spans between corner (i - 1) and corner i in the half-space ring.
        c_prev = ring_arr[(i - 1) % n_sides]
        c_curr = ring_arr[i]
        b0 = np.array([c_prev[0], -half_h, c_prev[1]], dtype=np.float64)
        b1 = np.array([c_curr[0], -half_h, c_curr[1]], dtype=np.float64)
        t1 = np.array([c_curr[0], half_h, c_curr[1]], dtype=np.float64)
        t0 = np.array([c_prev[0], half_h, c_prev[1]], dtype=np.float64)

        rgb = ordered_faces[i]["rgb"]
        col = [rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0]
        add_quad(b0, b1, t1, t0, col, sample_points=True)

    # 2. Close top and bottom caps cleanly (neutral unscanned cap tint).
    cap_color = [0.78, 0.80, 0.84]
    top_center = np.array([0.0, half_h, 0.0], dtype=np.float64)
    bot_center = np.array([0.0, -half_h, 0.0], dtype=np.float64)

    for is_top in (True, False):
        y_val = half_h if is_top else -half_h
        center = top_center if is_top else bot_center
        base_c = len(mesh_verts)
        mesh_verts.append([float(center[0]), float(center[1]), float(center[2])])
        mesh_colors.append(cap_color)
        for i in range(n_sides):
            mesh_verts.append([float(ring_arr[i, 0]), float(y_val), float(ring_arr[i, 1])])
            mesh_colors.append(cap_color)
        for i in range(n_sides):
            v1 = base_c + 1 + i
            v2 = base_c + 1 + ((i + 1) % n_sides)
            if is_top:
                mesh_tris.append([base_c, v2, v1])
            else:
                mesh_tris.append([base_c, v1, v2])

    return (
        np.asarray(mesh_verts, dtype=np.float64),
        np.asarray(mesh_tris, dtype=np.int32),
        np.asarray(mesh_colors, dtype=np.float64),
        np.hstack([np.asarray(pc_pts, dtype=np.float64), np.asarray(pc_cols, dtype=np.float64)]),
    )


def reconstruct_multicolor_polyhedron(
    scan_dir: Path,
    scan_id: str,
    use_target_masks: bool,
    emit_progress: Callable[[int, str, str, float | None, int | None, int | None], None],
    check_cancelled: Callable[[], None],
) -> dict[str, Any]:
    """Reconstructs a multicolored polyhedron from 360-degree horizontal lateral-face views."""
    import open3d as o3d

    t0 = time.monotonic()

    # Stage 1: Validate dataset
    emit_progress(1, "Image Validation", "Validating polyhedron scan dataset...", 0.08, None, None)
    validation = validate_scan_dataset(scan_dir)
    check_cancelled()

    valid_files: list[Path] = validation["valid_files"]
    total_images = validation["image_count"]
    target_bboxes: dict[str, list[float]] = validation["target_bboxes"]
    warnings: list[str] = list(validation["warnings"])

    # Stage 2: Blur-resilient colored lateral face recognition across every view
    emit_progress(
        2,
        "Polyhedron Color-Face Recognition",
        f"Segmenting lateral colored faces across {total_images} images...",
        0.28,
        None,
        total_images,
    )
    recognizer = PolyhedronRecognizer()
    per_view_detections: list[dict[str, Any]] = []
    detected_view_count = 0

    for idx, img_path in enumerate(valid_files):
        check_cancelled()
        img = cv2.imread(str(img_path))
        if img is None:
            continue
        roi = target_bboxes.get(img_path.name) if use_target_masks else None
        det = recognizer.detect(img, roi_bbox=roi)
        if det.detected and det.face_count >= 1:
            detected_view_count += 1
            per_view_detections.append(det.to_dict())
        if idx % 4 == 0:
            frac = 0.28 + 0.24 * ((idx + 1) / max(total_images, 1))
            emit_progress(
                2,
                "Polyhedron Color-Face Recognition",
                f"Analyzed {idx + 1}/{total_images} frames ({detected_view_count} with faces)...",
                frac,
                detected_view_count,
                total_images,
            )

    if detected_view_count < 3:
        raise RuntimeError(
            f"Polyhedron recognizer detected colored lateral faces in only {detected_view_count}/{total_images} views. "
            "Ensure the multicolored polyhedron is locked inside the green outline and rotated horizontally."
        )

    # Stage 3: Global lateral face matching & cyclic order recovery
    emit_progress(
        3,
        "Horizontal Rotation & Face Matching",
        "Matching lateral faces across 360° horizontal views...",
        0.58,
        detected_view_count,
        total_images,
    )
    global_faces, view_obs = _match_global_lateral_faces(per_view_detections)
    check_cancelled()

    num_faces = len(global_faces)
    if num_faces < 3:
        raise RuntimeError(
            f"Only {num_faces} distinct lateral face color(s) were detected across views "
            "(a horizontal 360° polyhedron requires at least 3 lateral faces; 4 for a cube). "
            "Rotate the object a full 360° around its vertical axis."
        )

    cyclic_order = _order_lateral_faces_around_vertical_axis(num_faces, view_obs)
    ordered_faces = [global_faces[i] for i in cyclic_order]

    # Stage 4: Build watertight 3D lateral-face polyhedron mesh
    emit_progress(
        4,
        "3D Lateral Polyhedron Geometry",
        f"Constructing watertight {num_faces}-sided 3D polyhedron (top/bottom caps inferred)...",
        0.78,
        len(view_obs),
        total_images,
    )
    verts, tris, vcols, pc_data = _build_horizontal_prism_mesh(ordered_faces)
    check_cancelled()

    # Stage 5: Save point cloud, mesh, and report
    emit_progress(
        5,
        "Saving 3D Polyhedron Model",
        f"Writing colored mesh ({len(tris)} tris) and point cloud ({len(pc_data)} pts)...",
        0.92,
        len(view_obs),
        total_images,
    )
    recon_dir = scan_dir / "reconstruction"
    pc_dir = scan_dir / "pointcloud"
    mesh_dir = scan_dir / "mesh"
    recon_dir.mkdir(parents=True, exist_ok=True)
    pc_dir.mkdir(parents=True, exist_ok=True)
    mesh_dir.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="scanner_poly_") as tmp_dir:
        tmp = Path(tmp_dir)
        tmp_pc = tmp / "cloud_clean.ply"
        tmp_mesh_ply = tmp / "model.ply"
        tmp_mesh_obj = tmp / "model.obj"

        pcd = o3d.geometry.PointCloud()
        pcd.points = o3d.utility.Vector3dVector(pc_data[:, :3])
        pcd.colors = o3d.utility.Vector3dVector(pc_data[:, 3:6])
        o3d.io.write_point_cloud(str(tmp_pc), pcd, write_ascii=False)

        mesh = o3d.geometry.TriangleMesh()
        mesh.vertices = o3d.utility.Vector3dVector(verts)
        mesh.triangles = o3d.utility.Vector3iVector(tris)
        mesh.vertex_colors = o3d.utility.Vector3dVector(vcols)
        mesh.compute_vertex_normals()
        o3d.io.write_triangle_mesh(str(tmp_mesh_ply), mesh, write_ascii=False)
        o3d.io.write_triangle_mesh(str(tmp_mesh_obj), mesh, write_ascii=True)

        final_pc = pc_dir / "cloud_clean.ply"
        final_mesh_ply = mesh_dir / "model.ply"
        final_mesh_obj = mesh_dir / "model.obj"
        shutil.copy2(tmp_pc, final_pc)
        shutil.copy2(tmp_mesh_ply, final_mesh_ply)
        shutil.copy2(tmp_mesh_obj, final_mesh_obj)

    elapsed = round(time.monotonic() - t0, 2)
    face_summary = " -> ".join(
        f"{f['color_name']} ({f['observations']} views)" for f in ordered_faces
    )
    warnings.insert(
        0,
        f"Horizontal 360° Polyhedron: {num_faces} lateral faces reconstructed in cyclic order [{face_summary}] (top/bottom caps inferred).",
    )

    report = {
        "scan_id": scan_id,
        "mesh_method": "polyhedron_horizontal_360",
        "used_target_masks": use_target_masks,
        "total_images": total_images,
        "registered_images": len(view_obs),
        "point_count": int(len(pc_data)),
        "vertex_count": int(len(verts)),
        "triangle_count": int(len(tris)),
        "point_cloud_path": str(final_pc),
        "mesh_path": str(final_mesh_ply),
        "mesh_obj_path": str(final_mesh_obj),
        "elapsed_seconds": elapsed,
        "detected_faces": ordered_faces,
        "warnings": warnings,
    }
    (recon_dir / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report
