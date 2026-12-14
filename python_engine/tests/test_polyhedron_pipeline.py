from __future__ import annotations

import math
import sys
import tempfile
import unittest
from pathlib import Path

import cv2
import numpy as np

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.polyhedron_recognizer import (  # noqa: E402
    HorizontalRotationTracker,
    PolyhedronRecognizer,
)
from scanner_engine.polyhedron_reconstructor import reconstruct_multicolor_polyhedron  # noqa: E402


def _render_blurry_colored_cube(yaw: float, pitch: float, blur_ksize: int = 7) -> np.ndarray:
    """Renders a 6-face solid-colored 3D cube with realistic webcam blur and mild shading."""
    w, h = 480, 360
    img = np.full((h, w, 3), 232, dtype=np.uint8)  # light neutral background

    # 8 cube corners
    verts = np.array(
        [
            [-1, -1, -1],
            [1, -1, -1],
            [1, 1, -1],
            [-1, 1, -1],
            [-1, -1, 1],
            [1, -1, 1],
            [1, 1, 1],
            [-1, 1, 1],
        ],
        dtype=np.float64,
    )

    # 6 distinct solid-color faces in BGR
    faces = [
        ([4, 5, 6, 7], (40, 40, 220)),   # +Z Red
        ([0, 3, 2, 1], (220, 90, 35)),   # -Z Blue
        ([1, 2, 6, 5], (45, 195, 60)),   # +X Green
        ([0, 4, 7, 3], (35, 215, 235)),  # -X Yellow
        ([3, 7, 6, 2], (215, 55, 200)),  # +Y Magenta
        ([0, 1, 5, 4], (225, 200, 40)),  # -Y Cyan
    ]

    cy, sy = math.cos(yaw), math.sin(yaw)
    cp, sp = math.cos(pitch), math.sin(pitch)
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rx = np.array([[1, 0, 0], [0, cp, -sp], [0, sp, cp]])
    rot = rx @ ry
    rv = (rot @ verts.T).T

    draw_list = []
    for idxs, bgr in faces:
        pts3 = rv[idxs]
        v1 = pts3[1] - pts3[0]
        v2 = pts3[2] - pts3[0]
        normal = np.cross(v1, v2)
        nlen = np.linalg.norm(normal)
        if nlen < 1e-6:
            continue
        normal /= nlen
        # Camera looks down -Z; front-facing faces have normal[2] > 0.
        if normal[2] <= 0.12:
            continue
        depth = float(np.mean(pts3[:, 2]))
        shade = 0.72 + 0.28 * float(normal[2])
        shaded_bgr = tuple(int(min(255, max(0, c * shade))) for c in bgr)
        proj = []
        for p in pts3:
            z = 4.6 - p[2]
            sx = int(round(w * 0.5 + (p[0] / z) * 420.0))
            sy_p = int(round(h * 0.5 - (p[1] / z) * 420.0))
            proj.append([sx, sy_p])
        draw_list.append((depth, np.array(proj, dtype=np.int32), shaded_bgr))

    draw_list.sort(key=lambda item: item[0])
    for _, poly, color in draw_list:
        cv2.fillConvexPoly(img, poly, color)

    # Simulate slightly blurry low-quality webcam footage + mild sensor noise.
    if blur_ksize >= 3:
        img = cv2.GaussianBlur(img, (blur_ksize, blur_ksize), sigmaX=1.8)
    return img


class PolyhedronPipelineTests(unittest.TestCase):
    def test_recognizes_multiple_colored_faces_on_blurry_footage(self) -> None:
        recognizer = PolyhedronRecognizer()
        # Oblique corner view shows 3 distinct colored faces simultaneously.
        blurry = _render_blurry_colored_cube(yaw=0.65, pitch=0.52, blur_ksize=9)
        det = recognizer.detect(blurry)

        self.assertTrue(det.detected)
        self.assertGreaterEqual(det.face_count, 3)
        self.assertIsNotNone(det.bbox)
        self.assertGreaterEqual(len(det.adjacencies), 2)

    def test_horizontal_360_rotation_tracker_detects_all_4_lateral_faces_and_completes_cycle(self) -> None:
        recognizer = PolyhedronRecognizer()
        rot_tracker = HorizontalRotationTracker(expected_lateral_faces=4)

        last_state = None
        auto_captures = 0
        # Rotate horizontally around vertical Y axis (pitch = 0.0 -> only 4 lateral faces visible).
        for step in range(26):
            yaw = (step / 24.0) * math.tau
            frame = _render_blurry_colored_cube(yaw=yaw, pitch=0.0, blur_ksize=7)
            det = recognizer.detect(frame)
            state = rot_tracker.update(det)
            last_state = state
            if state["should_auto_capture"]:
                rot_tracker.mark_captured(state["visible_global_ids"])
                auto_captures += 1
            if state["cycle_completed"]:
                break

        assert last_state is not None
        self.assertEqual(last_state["seen_face_count"], 4)
        self.assertTrue(last_state["cycle_completed"])
        self.assertGreaterEqual(last_state["estimated_angle_deg"], 359.0)
        self.assertGreaterEqual(auto_captures, 8)
        for face in last_state["seen_faces"]:
            self.assertGreaterEqual(face["captured_views"], 1)

    def test_reconstructs_watertight_colored_3d_polyhedron_from_horizontal_only_blurry_views(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            scan_dir = Path(tmp) / "scan_poly"
            images_dir = scan_dir / "images"
            images_dir.mkdir(parents=True)

            # Capture 20 horizontal-only viewpoints (pitch = 0.0) rotating 360° around vertical axis.
            # Top and bottom faces are NEVER visible in these frames.
            for idx in range(20):
                yaw = (idx / 20.0) * math.tau + 0.1
                frame = _render_blurry_colored_cube(yaw=yaw, pitch=0.0, blur_ksize=7)
                cv2.imwrite(str(images_dir / f"frame_{idx + 1:04d}.jpg"), frame)

            report = reconstruct_multicolor_polyhedron(
                scan_dir=scan_dir,
                scan_id="scan_poly",
                use_target_masks=False,
                emit_progress=lambda *_args: None,
                check_cancelled=lambda: None,
            )

            self.assertEqual(report["mesh_method"], "polyhedron_horizontal_360")
            self.assertEqual(len(report["detected_faces"]), 4)
            self.assertGreaterEqual(report["triangle_count"], 12)
            self.assertGreater(report["point_count"], 100)
            self.assertTrue(Path(report["mesh_path"]).is_file())
            self.assertTrue(Path(report["point_cloud_path"]).is_file())
            self.assertTrue((scan_dir / "reconstruction" / "report.json").is_file())


if __name__ == "__main__":
    unittest.main()
