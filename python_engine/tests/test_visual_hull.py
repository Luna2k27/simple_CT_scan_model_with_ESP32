from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import cv2
import numpy as np

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.calibration import (  # noqa: E402
    default_calibration,
    estimate_turntable_axis_from_masks,
    load_calibration,
    save_calibration,
)
from scanner_engine.reconstruction_engine import export_3d_model  # noqa: E402
from scanner_engine.scan_manager import (  # noqa: E402
    ScanSessionManager,
    generate_angle_sequence,
    validate_turntable_dataset,
)
from scanner_engine.visual_hull import (  # noqa: E402
    compute_virtual_camera_pose,
    reconstruct_visual_hull,
)


def _render_synthetic_box_view(
    yaw_deg: float,
    calib_width: int = 320,
    calib_height: int = 240,
    fx: float = 280.0,
    fy: float = 280.0,
    cam_dist: float = 0.45,
) -> tuple[np.ndarray, np.ndarray]:
    """Renders a 3D rectangular prism (0.10 x 0.14 x 0.06 m) from a virtual orbiting camera."""
    R, t, _ = compute_virtual_camera_pose(yaw_deg=yaw_deg, camera_distance_m=cam_dist)
    cx, cy = calib_width * 0.5, calib_height * 0.5

    hx, hy, hz = 0.05, 0.07, 0.03
    corners = np.array(
        [
            [-hx, -hy, -hz],
            [hx, -hy, -hz],
            [hx, hy, -hz],
            [-hx, hy, -hz],
            [-hx, -hy, hz],
            [hx, -hy, hz],
            [hx, hy, hz],
            [-hx, hy, hz],
        ],
        dtype=np.float64,
    )
    pc = corners @ R.T + t[None, :]
    us = (pc[:, 0] / pc[:, 2]) * fx + cx
    vs = (pc[:, 1] / pc[:, 2]) * fy + cy
    pts_2d = np.column_stack([us, vs]).astype(np.int32)
    hull = cv2.convexHull(pts_2d)

    bg = np.full((calib_height, calib_width, 3), (235, 235, 235), dtype=np.uint8)
    img = bg.copy()
    # Vary side color mildly by yaw angle so vertex coloring is visibly non-uniform
    hue_b = int(60 + 140 * (0.5 + 0.5 * np.sin(np.radians(yaw_deg))))
    hue_r = int(60 + 140 * (0.5 + 0.5 * np.cos(np.radians(yaw_deg))))
    cv2.fillConvexPoly(img, hull, (hue_b, 120, hue_r))

    mask = np.zeros((calib_height, calib_width), dtype=np.uint8)
    cv2.fillConvexPoly(mask, hull, 255)
    return img, mask


class VisualHullAndTurntableTests(unittest.TestCase):
    def test_calibration_save_load_and_axis_estimation(self) -> None:
        calib = default_calibration(width=640, height=480, horizontal_fov_deg=60.0)
        self.assertFalse(calib.calibrated)
        with tempfile.TemporaryDirectory() as tmp:
            path = save_calibration(calib, Path(tmp) / "camera_calibration.json")
            loaded = load_calibration(path)
            self.assertIsNotNone(loaded)
            assert loaded is not None
            self.assertAlmostEqual(loaded.fx, calib.fx, places=2)
            self.assertEqual(loaded.image_width, 640)

        masks = []
        for deg in range(0, 360, 30):
            _, mask = _render_synthetic_box_view(deg)
            masks.append(mask)
        axis_u, center_v, base_v = estimate_turntable_axis_from_masks(masks)
        self.assertAlmostEqual(axis_u, 0.5, delta=0.03)
        self.assertAlmostEqual(center_v, 0.5, delta=0.03)
        self.assertGreater(base_v, 0.55)

    def test_full_36_view_turntable_scan_validation_visual_hull_and_export(self) -> None:
        angles = generate_angle_sequence(360.0, 10.0)
        self.assertEqual(len(angles), 36)
        self.assertEqual(angles[0], 0.0)
        self.assertEqual(angles[-1], 350.0)

        with tempfile.TemporaryDirectory() as tmp:
            scan_dir = Path(tmp) / "scan_001"
            mgr = ScanSessionManager()
            bg = np.full((240, 320, 3), (235, 235, 235), dtype=np.uint8)
            mgr.segmenter.set_background_reference(bg)

            mgr.start_session(
                session_dir=scan_dir,
                scan_id="scan_001",
                mode="automated_turntable",
                scan_config={
                    "rotation_range": 360.0,
                    "angle_step": 10.0,
                    "capture_frames": 3,
                    "settle_time_ms": 500,
                    "auto_segmentation": True,
                    "reconstruction_method": "visual_hull",
                },
            )

            calib = default_calibration(width=320, height=240)
            calib.fx = 280.0
            calib.fy = 280.0
            calib.cx = 160.0
            calib.cy = 120.0
            calib.calibrated = True
            calib.calibration_method = "synthetic_exact"
            save_calibration(calib, scan_dir / "metadata" / "camera_calibration.json")

            for idx, ang in enumerate(angles):
                img, _ = _render_synthetic_box_view(ang)
                blurry = cv2.GaussianBlur(img, (9, 9), 3.0)
                rec = mgr.capture_angle_burst(
                    bgr_frames=[blurry, img, blurry],
                    commanded_angle_deg=ang,
                    capture_index=idx,
                    actual_angle_deg=ang,
                    auto_segment=True,
                )
                self.assertEqual(rec["segmentation_status"], "valid")

            mgr.finish_session()

            # Verify non-overwrite guard
            with self.assertRaises(RuntimeError):
                mgr.start_session(
                    session_dir=scan_dir,
                    scan_id="scan_001",
                    mode="automated_turntable",
                    overwrite=False,
                )

            val = validate_turntable_dataset(scan_dir, blur_threshold=1.0)
            self.assertTrue(val["complete"])
            self.assertEqual(val["expected_count"], 36)
            self.assertEqual(val["captured_count"], 36)
            self.assertEqual(val["valid_mask_count"], 36)
            self.assertEqual(val["missing_angles"], [])

            report = reconstruct_visual_hull(
                scan_dir=scan_dir,
                scan_id="scan_001",
                voxel_resolution=56,
            )
            self.assertEqual(report["registered_images"], 36)
            self.assertGreater(report["point_count"], 500)
            self.assertGreater(report["triangle_count"], 500)
            self.assertTrue(Path(report["point_cloud_path"]).is_file())
            self.assertTrue(Path(report["mesh_path"]).is_file())
            self.assertTrue(Path(report["mesh_obj_path"]).is_file())
            self.assertIsNotNone(report["mesh_glb_path"])
            self.assertTrue(Path(report["mesh_glb_path"]).is_file())

            # Verify geometry aspect ratio matches prism (Y > X > Z)
            import open3d as o3d

            mesh = o3d.io.read_triangle_mesh(report["mesh_path"])
            bbox = mesh.get_axis_aligned_bounding_box()
            ext = bbox.get_extent()
            self.assertGreater(ext[1], ext[0])  # height (0.14) > width (0.10)
            self.assertGreater(ext[0], ext[2])  # width (0.10) > depth (0.06)

            # Verify export_3d_model to PLY, OBJ, GLB
            for fmt in ("ply", "obj", "glb"):
                out = Path(tmp) / "exports" / f"prism.{fmt}"
                exp = export_3d_model(
                    source_mesh_path=report["mesh_path"],
                    source_point_cloud_path=report["point_cloud_path"],
                    output_path=out,
                    export_format=fmt,
                )
                self.assertEqual(exp["format"], fmt)
                self.assertGreater(exp["bytes"], 100)
                self.assertTrue(Path(exp["output_path"]).is_file())

            # Verify JSON-Lines worker IPC commands: validate_scan_dataset & export_model
            import io
            import json
            from scanner_engine.worker import run_worker

            ipc_export = Path(tmp) / "exports" / "ipc_out.glb"
            reqs = "\n".join(
                [
                    json.dumps(
                        {
                            "id": "v1",
                            "command": "validate_scan_dataset",
                            "protocol_version": "1.0",
                            "payload": {"scan_dir": str(scan_dir), "blur_threshold": 1.0},
                        }
                    ),
                    json.dumps(
                        {
                            "id": "e1",
                            "command": "export_model",
                            "protocol_version": "1.0",
                            "payload": {
                                "mesh_path": report["mesh_path"],
                                "point_cloud_path": report["point_cloud_path"],
                                "output_path": str(ipc_export),
                                "format": "glb",
                            },
                        }
                    ),
                    json.dumps(
                        {
                            "id": "s1",
                            "command": "shutdown",
                            "protocol_version": "1.0",
                            "payload": {},
                        }
                    ),
                ]
            )
            out_buf = io.StringIO()
            rc = run_worker(stdin=io.StringIO(reqs + "\n"), stdout=out_buf)
            self.assertEqual(rc, 0)
            resps = [json.loads(line) for line in out_buf.getvalue().strip().splitlines()]
            self.assertEqual(len(resps), 3)
            self.assertTrue(resps[0]["ok"])
            self.assertEqual(resps[0]["event"], "scan_dataset_validated")
            self.assertTrue(resps[0]["payload"]["complete"])
            self.assertTrue(resps[1]["ok"])
            self.assertEqual(resps[1]["event"], "model_exported")
            self.assertTrue(ipc_export.is_file())


if __name__ == "__main__":
    unittest.main()
