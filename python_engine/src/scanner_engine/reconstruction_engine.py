"""Multi-stage 3D photogrammetry reconstruction pipeline using pycolmap and Open3D."""

from __future__ import annotations

import json
import shutil
import tempfile
import threading
import time
from pathlib import Path
from typing import Any, Callable

import cv2
import numpy as np

from scanner_engine.protocol import EngineResponse

VALID_IMAGE_EXTS = {".jpg", ".jpeg", ".png", ".bmp"}


def _needs_ascii_staging(path: Path) -> bool:
    try:
        str(path).encode("ascii")
        return False
    except UnicodeEncodeError:
        return True


def validate_scan_dataset(scan_dir: Path) -> dict[str, Any]:
    """Stage 1: Validates captured images, dimensions, blur scores, and optional target masks."""
    images_dir = scan_dir / "images"
    if not images_dir.is_dir():
        raise RuntimeError(f"Scan images directory not found: '{images_dir}'")

    image_files = sorted(
        p for p in images_dir.iterdir() if p.is_file() and p.suffix.lower() in VALID_IMAGE_EXTS
    )
    if len(image_files) < 3:
        raise RuntimeError(
            f"At least 3 images are required for Structure-from-Motion (found {len(image_files)})."
        )

    metadata_bboxes: dict[str, list[float]] = {}
    meta_path = scan_dir / "metadata.json"
    if meta_path.is_file():
        try:
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
            for item in meta.get("images", []):
                fname = item.get("filename")
                bbox = item.get("target_bbox")
                if isinstance(fname, str) and isinstance(bbox, list) and len(bbox) == 4:
                    metadata_bboxes[fname] = [float(v) for v in bbox]
        except Exception:
            pass

    warnings: list[str] = []
    if len(image_files) < 8:
        warnings.append(
            f"Only {len(image_files)} images found; 12–30 overlapping views are recommended for complete 3D models."
        )

    valid_files: list[Path] = []
    blurry_count = 0
    dimensions: set[tuple[int, int]] = set()

    for img_path in image_files:
        img = cv2.imread(str(img_path))
        if img is None or img.size == 0:
            warnings.append(f"Unreadable image skipped: {img_path.name}")
            continue
        h, w = img.shape[:2]
        dimensions.add((w, h))
        gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
        sharpness = float(cv2.Laplacian(gray, cv2.CV_64F).var())
        if sharpness < 40.0:
            blurry_count += 1
        valid_files.append(img_path)

    if len(valid_files) < 3:
        raise RuntimeError("Fewer than 3 readable images remain after validation.")

    if blurry_count > 0:
        warnings.append(f"{blurry_count} image(s) appear severely blurred (sharpness < 40).")
    if len(dimensions) > 1:
        warnings.append("Dataset contains mixed image resolutions.")

    return {
        "valid_files": valid_files,
        "image_count": len(valid_files),
        "blurry_count": blurry_count,
        "target_bboxes": metadata_bboxes,
        "warnings": warnings,
    }


def _generate_roi_masks(
    valid_files: list[Path],
    target_bboxes: dict[str, list[float]],
    masks_dir: Path,
) -> bool:
    """Generates binary COLMAP masks (255 inside padded target_bbox, 0 outside) without modifying originals."""
    if not target_bboxes:
        return False

    masks_dir.mkdir(parents=True, exist_ok=True)
    created_any = False
    for img_path in valid_files:
        img = cv2.imread(str(img_path))
        if img is None:
            continue
        h, w = img.shape[:2]
        bbox = target_bboxes.get(img_path.name)
        if bbox is not None:
            nx, ny, nw, nh = bbox
            # Add generous padding so object edges and contact silhouettes are retained.
            pad_x = nw * 0.14
            pad_y = nh * 0.14
            x0 = max(0, int(round((nx - pad_x) * w)))
            y0 = max(0, int(round((ny - pad_y) * h)))
            x1 = min(w, int(round((nx + nw + pad_x) * w)))
            y1 = min(h, int(round((ny + nh + pad_y) * h)))
            mask = np.zeros((h, w), dtype=np.uint8)
            mask[y0:y1, x0:x1] = 255
            created_any = True
        else:
            mask = np.full((h, w), 255, dtype=np.uint8)

        # COLMAP looks for `<mask_path>/<image_filename>.png`.
        cv2.imwrite(str(masks_dir / f"{img_path.name}.png"), mask)

    return created_any


def _export_reconstruction_points(reconstruction: Any, ply_path: Path) -> int:
    """Exports COLMAP sparse 3D points with RGB colors to an ASCII/binary PLY via Open3D."""
    import open3d as o3d

    xyz_list: list[list[float]] = []
    rgb_list: list[list[float]] = []
    for pt in reconstruction.points3D.values():
        xyz = pt.xyz
        color = pt.color
        xyz_list.append([float(xyz[0]), float(xyz[1]), float(xyz[2])])
        rgb_list.append([float(color[0]) / 255.0, float(color[1]) / 255.0, float(color[2]) / 255.0])

    if not xyz_list:
        return 0

    pcd = o3d.geometry.PointCloud()
    pcd.points = o3d.utility.Vector3dVector(np.asarray(xyz_list, dtype=np.float64))
    pcd.colors = o3d.utility.Vector3dVector(np.asarray(rgb_list, dtype=np.float64))
    ply_path.parent.mkdir(parents=True, exist_ok=True)
    o3d.io.write_point_cloud(str(ply_path), pcd, write_ascii=False)
    return len(xyz_list)


def _process_point_cloud_and_mesh(
    raw_ply: Path,
    clean_ply: Path,
    mesh_ply: Path,
    mesh_obj: Path,
    mesh_method: str,
) -> dict[str, Any]:
    """Stages 6–8: Open3D outlier removal, normal estimation, and surface mesh reconstruction."""
    import open3d as o3d

    pcd = o3d.io.read_point_cloud(str(raw_ply))
    raw_count = len(pcd.points)
    if raw_count == 0:
        raise RuntimeError("Reconstructed point cloud contains 0 points.")

    # Stage 6: Outlier removal & normal estimation
    if raw_count >= 25:
        nb_neighbors = min(20, max(6, raw_count // 4))
        pcd, _ = pcd.remove_statistical_outlier(nb_neighbors=nb_neighbors, std_ratio=2.0)

    clean_count = len(pcd.points)
    if clean_count == 0:
        pcd = o3d.io.read_point_cloud(str(raw_ply))
        clean_count = len(pcd.points)

    if clean_count >= 6:
        pcd.estimate_normals(
            search_param=o3d.geometry.KDTreeSearchParamHybrid(radius=0.1, max_nn=min(30, clean_count))
        )
        try:
            pcd.orient_normals_consistent_tangent_plane(min(15, max(3, clean_count - 1)))
        except Exception:
            center = np.asarray(pcd.get_center(), dtype=np.float64)
            pcd.orient_normals_towards_camera_location(center)
            # Flip normals outward away from centroid.
            pcd.normals = o3d.utility.Vector3dVector(-np.asarray(pcd.normals))

    clean_ply.parent.mkdir(parents=True, exist_ok=True)
    o3d.io.write_point_cloud(str(clean_ply), pcd, write_ascii=False)

    # Stage 7: Surface mesh reconstruction
    mesh = o3d.geometry.TriangleMesh()
    mesh_warning: str | None = None
    if clean_count >= 12 and pcd.has_normals():
        try:
            if mesh_method == "ball_pivoting":
                distances = pcd.compute_nearest_neighbor_distance()
                avg_dist = float(np.mean(distances)) if len(distances) > 0 else 0.05
                radii = o3d.utility.DoubleVector([avg_dist * 1.5, avg_dist * 3.0, avg_dist * 6.0])
                mesh = o3d.geometry.TriangleMesh.create_from_point_cloud_ball_pivoting(pcd, radii)
            else:
                depth = 7 if clean_count >= 400 else 6
                mesh, densities = o3d.geometry.TriangleMesh.create_from_point_cloud_poisson(
                    pcd, depth=depth
                )
                densities_arr = np.asarray(densities)
                if len(densities_arr) > 0:
                    threshold = float(np.quantile(densities_arr, 0.08))
                    mesh.remove_vertices_by_mask(densities_arr < threshold)

            mesh.remove_degenerate_triangles()
            mesh.remove_duplicated_triangles()
            mesh.remove_duplicated_vertices()
            mesh.remove_non_manifold_edges()
            mesh.compute_vertex_normals()
        except Exception as exc:  # noqa: BLE001
            mesh_warning = f"Mesh generation produced no surface ({exc}); point cloud is still available."
            mesh = o3d.geometry.TriangleMesh()
    else:
        mesh_warning = (
            f"Too few points ({clean_count}) for dense mesh reconstruction; "
            "sparse point cloud saved."
        )

    mesh_ply.parent.mkdir(parents=True, exist_ok=True)
    vertex_count = len(mesh.vertices)
    triangle_count = len(mesh.triangles)
    saved_mesh_ply: str | None = None
    saved_mesh_obj: str | None = None

    if triangle_count > 0:
        o3d.io.write_triangle_mesh(str(mesh_ply), mesh, write_ascii=False)
        o3d.io.write_triangle_mesh(str(mesh_obj), mesh, write_ascii=True)
        saved_mesh_ply = str(mesh_ply)
        saved_mesh_obj = str(mesh_obj)

    return {
        "raw_point_count": raw_count,
        "point_count": clean_count,
        "vertex_count": vertex_count,
        "triangle_count": triangle_count,
        "point_cloud_path": str(clean_ply),
        "mesh_path": saved_mesh_ply,
        "mesh_obj_path": saved_mesh_obj,
        "mesh_warning": mesh_warning,
    }


class ReconstructionManager:
    """Runs photogrammetry reconstruction asynchronously with stage progress and cancellation."""

    def __init__(self, emit_event: Callable[[EngineResponse], None]) -> None:
        self._emit_event = emit_event
        self._lock = threading.Lock()
        self._cancel_event = threading.Event()
        self._thread: threading.Thread | None = None
        self._active_scan_id: str | None = None

    @property
    def is_running(self) -> bool:
        with self._lock:
            return self._thread is not None and self._thread.is_alive()

    def start(
        self,
        req_id: str,
        scan_dir: str,
        mesh_method: str = "poisson",
        use_target_masks: bool = True,
        pipeline: str = "standard",
    ) -> dict[str, Any]:
        with self._lock:
            if self._thread is not None and self._thread.is_alive():
                raise RuntimeError(
                    f"Reconstruction already running for '{self._active_scan_id}'."
                )

            scan_path = Path(scan_dir)
            scan_id = scan_path.name
            self._cancel_event.clear()
            self._active_scan_id = scan_id
            self._thread = threading.Thread(
                target=self._run_pipeline,
                args=(req_id, scan_path, scan_id, mesh_method, use_target_masks, pipeline),
                name="scanner-reconstruction",
                daemon=True,
            )
            self._thread.start()

        return {"scan_id": scan_id, "status": "started", "pipeline": pipeline}

    def cancel(self) -> bool:
        self._cancel_event.set()
        return self.is_running

    def _emit_progress(
        self,
        req_id: str,
        stage_index: int,
        stage_name: str,
        message: str,
        progress: float | None = None,
        registered_images: int | None = None,
        total_images: int | None = None,
    ) -> None:
        payload: dict[str, Any] = {
            "stage_index": stage_index,
            "stage_name": stage_name,
            "message": message,
            "progress": progress,
        }
        if registered_images is not None:
            payload["registered_images"] = registered_images
        if total_images is not None:
            payload["total_images"] = total_images

        self._emit_event(
            EngineResponse(
                id=req_id,
                event="reconstruction_progress",
                ok=True,
                payload=payload,
            )
        )

    def _check_cancelled(self) -> None:
        if self._cancel_event.is_set():
            raise InterruptedError("Reconstruction cancelled by user.")

    def _run_pipeline(
        self,
        req_id: str,
        scan_dir: Path,
        scan_id: str,
        mesh_method: str,
        use_target_masks: bool,
        pipeline: str = "standard",
    ) -> None:
        t0 = time.monotonic()
        staging_tmp: tempfile.TemporaryDirectory[str] | None = None
        try:
            if pipeline == "visual_hull":
                from scanner_engine.visual_hull import reconstruct_visual_hull

                report = reconstruct_visual_hull(
                    scan_dir=scan_dir,
                    scan_id=scan_id,
                    emit_progress=lambda idx, name, msg, prog, reg, tot: self._emit_progress(
                        req_id, idx, name, msg, prog, reg, tot
                    ),
                    check_cancelled=self._check_cancelled,
                )
                self._emit_event(
                    EngineResponse(
                        id=req_id,
                        event="reconstruction_completed",
                        ok=True,
                        payload=report,
                    )
                )
                return

            if pipeline == "polyhedron":
                from scanner_engine.polyhedron_reconstructor import (
                    reconstruct_multicolor_polyhedron,
                )

                report = reconstruct_multicolor_polyhedron(
                    scan_dir=scan_dir,
                    scan_id=scan_id,
                    use_target_masks=use_target_masks,
                    emit_progress=lambda idx, name, msg, prog, reg, tot: self._emit_progress(
                        req_id, idx, name, msg, prog, reg, tot
                    ),
                    check_cancelled=self._check_cancelled,
                )
                self._emit_event(
                    EngineResponse(
                        id=req_id,
                        event="reconstruction_completed",
                        ok=True,
                        payload=report,
                    )
                )
                return

            import pycolmap

            # Keep C++ COLMAP logs from interleaving with JSON-Lines stdout.
            try:
                pycolmap.logging.alsologtostderr = False
                pycolmap.logging.minloglevel = pycolmap.logging.Level.error
            except Exception:
                pass

            # Stage 1: Image Validation
            self._emit_progress(req_id, 1, "Image Validation", "Validating dataset...", 0.05)
            validation = validate_scan_dataset(scan_dir)
            self._check_cancelled()

            valid_files: list[Path] = validation["valid_files"]
            total_images: int = validation["image_count"]
            warnings: list[str] = list(validation["warnings"])

            recon_out_dir = scan_dir / "reconstruction"
            pc_out_dir = scan_dir / "pointcloud"
            mesh_out_dir = scan_dir / "mesh"
            recon_out_dir.mkdir(parents=True, exist_ok=True)
            pc_out_dir.mkdir(parents=True, exist_ok=True)
            mesh_out_dir.mkdir(parents=True, exist_ok=True)

            # Use ASCII staging directory if scan_dir contains non-ASCII chars (Windows C++ safety).
            if _needs_ascii_staging(scan_dir):
                staging_tmp = tempfile.TemporaryDirectory(prefix="scanner_recon_")
                work_root = Path(staging_tmp.name)
                work_images = work_root / "images"
                work_images.mkdir(parents=True, exist_ok=True)
                for src in valid_files:
                    shutil.copy2(src, work_images / src.name)
            else:
                work_root = recon_out_dir
                work_images = scan_dir / "images"

            work_masks = work_root / "masks"
            has_masks = False
            if use_target_masks and validation["target_bboxes"]:
                has_masks = _generate_roi_masks(
                    [work_images / f.name for f in valid_files],
                    validation["target_bboxes"],
                    work_masks,
                )

            db_path = work_root / "database.db"
            if db_path.exists():
                db_path.unlink()
            sparse_dir = work_root / "sparse"
            if sparse_dir.exists():
                shutil.rmtree(sparse_dir, ignore_errors=True)
            sparse_dir.mkdir(parents=True, exist_ok=True)

            # Stage 2: Feature Extraction
            self._emit_progress(
                req_id,
                2,
                "Feature Extraction",
                f"Extracting SIFT features from {total_images} images"
                + (" (target ROI masked)..." if has_masks else "..."),
                0.20,
                total_images=total_images,
            )
            reader_opts = pycolmap.ImageReaderOptions()
            if has_masks:
                reader_opts.mask_path = str(work_masks)
            extract_opts = pycolmap.FeatureExtractionOptions()
            extract_opts.sift.peak_threshold = 0.004
            extract_opts.sift.max_num_features = 4096

            pycolmap.extract_features(
                database_path=db_path,
                image_path=work_images,
                camera_mode=pycolmap.CameraMode.SINGLE,
                reader_options=reader_opts,
                extraction_options=extract_opts,
                device=pycolmap.Device.cpu,
            )
            self._check_cancelled()

            # Stage 3: Feature Matching
            self._emit_progress(
                req_id,
                3,
                "Feature Matching",
                "Matching visual features across viewpoints...",
                0.42,
                total_images=total_images,
            )
            pycolmap.match_exhaustive(
                database_path=db_path,
                device=pycolmap.Device.cpu,
            )
            self._check_cancelled()

            # Stage 4: Structure from Motion
            self._emit_progress(
                req_id,
                4,
                "Structure from Motion",
                "Estimating camera poses and triangulating sparse 3D points...",
                None,
                total_images=total_images,
            )
            mapper_opts = pycolmap.IncrementalPipelineOptions()
            mapper_opts.min_num_matches = 12
            reconstructions = pycolmap.incremental_mapping(
                database_path=db_path,
                image_path=work_images,
                output_path=sparse_dir,
                options=mapper_opts,
            )
            self._check_cancelled()

            # If ROI-masked SfM could not register enough views on a small/dark object,
            # explain clearly and preserve all original images rather than faking results.
            if not reconstructions:
                hint = (
                    " Try turning off 'Use Target ROI Masks' or scanning an object with clearer "
                    "surface texture/patterns (solid glossy/matte black surfaces yield very few "
                    "SIFT keypoints) using ~20–30° rotation steps and steady lighting."
                )
                raise RuntimeError(
                    f"Structure-from-Motion could not register camera poses across the {total_images} images.{hint}"
                )

            best_recon = max(
                reconstructions.values(),
                key=lambda r: (r.num_reg_images(), r.num_points3D()),
            )
            reg_images = int(best_recon.num_reg_images())
            raw_pts = int(best_recon.num_points3D())
            if reg_images < total_images:
                warnings.append(
                    f"Registered {reg_images}/{total_images} images (some views had insufficient overlap or texture)."
                )

            # Stage 5: Multi-View Stereo
            if getattr(pycolmap, "has_cuda", False):
                self._emit_progress(
                    req_id,
                    5,
                    "Multi-View Stereo",
                    "CUDA detected; running dense stereo...",
                    0.68,
                    registered_images=reg_images,
                    total_images=total_images,
                )
            else:
                warnings.append(
                    "GPU Multi-View Stereo skipped (pycolmap CPU build has no CUDA); "
                    "reconstructing surface from SfM 3D points with Open3D."
                )
                self._emit_progress(
                    req_id,
                    5,
                    "Multi-View Stereo",
                    "Skipped GPU MVS (CPU-only pycolmap); continuing to Open3D...",
                    0.68,
                    registered_images=reg_images,
                    total_images=total_images,
                )

            self._check_cancelled()

            # Stage 6 & 7: Point Cloud Processing & Mesh Reconstruction (Open3D)
            self._emit_progress(
                req_id,
                6,
                "Point Cloud & Mesh Processing",
                f"Processing {raw_pts} 3D points and building {mesh_method} mesh with Open3D...",
                0.82,
                registered_images=reg_images,
                total_images=total_images,
            )

            raw_ply = work_root / "cloud_raw.ply"
            exported = _export_reconstruction_points(best_recon, raw_ply)
            if exported == 0:
                raise RuntimeError("SfM completed with 0 triangulated 3D points.")

            # Save processed files inside work_root first (ASCII-safe for Open3D C++ I/O),
            # then copy back to the real scan directories.
            work_clean_ply = work_root / "cloud_clean.ply"
            work_mesh_ply = work_root / "model.ply"
            work_mesh_obj = work_root / "model.obj"

            o3d_stats = _process_point_cloud_and_mesh(
                raw_ply=raw_ply,
                clean_ply=work_clean_ply,
                mesh_ply=work_mesh_ply,
                mesh_obj=work_mesh_obj,
                mesh_method=mesh_method,
            )
            if o3d_stats.get("mesh_warning"):
                warnings.append(str(o3d_stats["mesh_warning"]))

            final_pc_ply = pc_out_dir / "cloud_clean.ply"
            shutil.copy2(work_clean_ply, final_pc_ply)

            final_mesh_ply: Path | None = None
            final_mesh_obj: Path | None = None
            if o3d_stats["mesh_path"] is not None:
                final_mesh_ply = mesh_out_dir / "model.ply"
                final_mesh_obj = mesh_out_dir / "model.obj"
                shutil.copy2(work_mesh_ply, final_mesh_ply)
                shutil.copy2(work_mesh_obj, final_mesh_obj)

            elapsed = round(time.monotonic() - t0, 2)
            report = {
                "scan_id": scan_id,
                "mesh_method": mesh_method,
                "used_target_masks": has_masks,
                "total_images": total_images,
                "registered_images": reg_images,
                "point_count": o3d_stats["point_count"],
                "vertex_count": o3d_stats["vertex_count"],
                "triangle_count": o3d_stats["triangle_count"],
                "point_cloud_path": str(final_pc_ply),
                "mesh_path": str(final_mesh_ply) if final_mesh_ply else None,
                "mesh_obj_path": str(final_mesh_obj) if final_mesh_obj else None,
                "elapsed_seconds": elapsed,
                "warnings": warnings,
            }
            (recon_out_dir / "report.json").write_text(
                json.dumps(report, indent=2), encoding="utf-8"
            )

            self._emit_event(
                EngineResponse(
                    id=req_id,
                    event="reconstruction_completed",
                    ok=True,
                    payload=report,
                )
            )
        except InterruptedError as exc:
            self._emit_event(
                EngineResponse(
                    id=req_id,
                    event="reconstruction_failed",
                    ok=False,
                    error={"code": "RECONSTRUCTION_CANCELLED", "message": str(exc)},
                )
            )
        except Exception as exc:  # noqa: BLE001
            self._emit_event(
                EngineResponse(
                    id=req_id,
                    event="reconstruction_failed",
                    ok=False,
                    error={"code": "RECONSTRUCTION_FAILED", "message": str(exc)},
                )
            )
        finally:
            if staging_tmp is not None:
                staging_tmp.cleanup()
            with self._lock:
                self._active_scan_id = None


def export_3d_model(
    source_mesh_path: str | Path | None,
    source_point_cloud_path: str | Path | None,
    output_path: str | Path,
    export_format: str,
) -> dict[str, Any]:
    """Exports a reconstructed mesh or point cloud to PLY, OBJ, STL, GLB, or GLTF via Open3D."""
    import open3d as o3d

    fmt = export_format.strip().lower().lstrip(".")
    if fmt not in {"ply", "obj", "stl", "glb", "gltf"}:
        raise ValueError(f"Unsupported export format '{export_format}'")

    dest = Path(output_path)
    if dest.suffix.lower() != f".{fmt}":
        dest = dest.with_suffix(f".{fmt}")
    dest.parent.mkdir(parents=True, exist_ok=True)

    mesh_src = Path(source_mesh_path) if source_mesh_path else None
    pc_src = Path(source_point_cloud_path) if source_point_cloud_path else None
    has_mesh = mesh_src is not None and mesh_src.is_file()
    has_pc = pc_src is not None and pc_src.is_file()

    if not has_mesh and not has_pc:
        raise RuntimeError("No reconstructed mesh or point cloud file exists to export.")
    if fmt != "ply" and not has_mesh:
        raise RuntimeError(
            f"Format '.{fmt}' requires a triangle mesh; only a point cloud is available (export as PLY instead)."
        )

    # Stage through ASCII temp dir so Open3D C++ I/O handles non-ASCII Windows paths safely.
    with tempfile.TemporaryDirectory(prefix="scanner_export_") as tmp_dir:
        tmp = Path(tmp_dir)
        tmp_out = tmp / f"export.{fmt}"
        exported_kind = "mesh"

        if has_mesh:
            assert mesh_src is not None
            tmp_in = tmp / f"in_mesh{mesh_src.suffix}"
            shutil.copy2(mesh_src, tmp_in)
            mesh = o3d.io.read_triangle_mesh(str(tmp_in))
            if len(mesh.triangles) > 0:
                if fmt == "stl" and not mesh.has_triangle_normals():
                    mesh.compute_triangle_normals()
                ok = bool(o3d.io.write_triangle_mesh(str(tmp_out), mesh))
                if not ok:
                    raise RuntimeError(f"Open3D failed to write '.{fmt}' mesh.")
            elif fmt == "ply" and has_pc:
                assert pc_src is not None
                tmp_pc_in = tmp / f"in_pc{pc_src.suffix}"
                shutil.copy2(pc_src, tmp_pc_in)
                pcd = o3d.io.read_point_cloud(str(tmp_pc_in))
                ok = bool(o3d.io.write_point_cloud(str(tmp_out), pcd, write_ascii=False))
                exported_kind = "point_cloud"
                if not ok:
                    raise RuntimeError("Open3D failed to write PLY point cloud.")
            else:
                raise RuntimeError("Source mesh contains 0 triangles.")
        else:
            assert pc_src is not None
            tmp_pc_in = tmp / f"in_pc{pc_src.suffix}"
            shutil.copy2(pc_src, tmp_pc_in)
            pcd = o3d.io.read_point_cloud(str(tmp_pc_in))
            ok = bool(o3d.io.write_point_cloud(str(tmp_out), pcd, write_ascii=False))
            exported_kind = "point_cloud"
            if not ok:
                raise RuntimeError("Open3D failed to write PLY point cloud.")

        if not tmp_out.is_file() or tmp_out.stat().st_size == 0:
            raise RuntimeError(f"Export validation failed: empty output file for '.{fmt}'.")

        shutil.copy2(tmp_out, dest)
        # Copy companion .bin/.mtl files if Open3D emitted them (e.g. GLTF / OBJ).
        for companion in tmp.iterdir():
            if companion.name == tmp_out.name or companion.name.startswith("in_"):
                continue
            if companion.is_file():
                shutil.copy2(companion, dest.parent / companion.name)

    size_bytes = dest.stat().st_size
    if size_bytes == 0:
        raise RuntimeError(f"Exported file '{dest}' is empty.")

    return {
        "output_path": str(dest),
        "format": fmt,
        "kind": exported_kind,
        "bytes": int(size_bytes),
    }
