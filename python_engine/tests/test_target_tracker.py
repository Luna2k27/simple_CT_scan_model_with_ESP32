from __future__ import annotations

import sys
import unittest
from pathlib import Path

import cv2
import numpy as np

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.target_tracker import TargetTracker  # noqa: E402


class TargetTrackerTests(unittest.TestCase):
    def _scene_with_object(self, ox: int, oy: int) -> np.ndarray:
        frame = np.full((240, 320, 3), 230, dtype=np.uint8)
        # Textured colored object at (ox, oy) size 64x64
        cv2.rectangle(frame, (ox, oy), (ox + 64, oy + 64), (40, 90, 180), -1)
        cv2.circle(frame, (ox + 32, oy + 32), 16, (20, 200, 220), -1)
        cv2.line(frame, (ox + 8, oy + 12), (ox + 56, oy + 52), (240, 240, 240), 3)
        return frame

    def test_click_locks_onto_object_and_tracks_motion(self) -> None:
        tracker = TargetTracker()
        frame1 = self._scene_with_object(80, 70)

        # Click center of object (~112/320, 102/240)
        locked = tracker.select_point(frame1, 112.0 / 320.0, 102.0 / 240.0)
        self.assertTrue(locked["locked"])
        self.assertEqual(locked["status"], "locked")
        self.assertIsNotNone(locked["bbox"])

        x1 = locked["bbox"][0]

        # Shift object 30px right and update tracker a few frames
        frame2 = self._scene_with_object(110, 70)
        res = None
        for _ in range(4):
            res = tracker.update(frame2)
        assert res is not None
        self.assertEqual(res["status"], "locked")
        self.assertGreater(res["bbox"][0], x1 + 0.04)

    def test_can_reselect_other_target_and_clear(self) -> None:
        tracker = TargetTracker()
        frame = self._scene_with_object(40, 60)
        cv2.rectangle(frame, (200, 120), (260, 180), (170, 50, 40), -1)

        first = tracker.select_point(frame, 70.0 / 320.0, 90.0 / 240.0)
        second = tracker.select_point(frame, 230.0 / 320.0, 150.0 / 240.0)
        self.assertGreater(second["bbox"][0], first["bbox"][0])

        cleared = tracker.clear()
        self.assertFalse(cleared["locked"])
        self.assertIsNone(cleared["bbox"])

    def test_multicolor_object_locks_whole_object_and_survives_360_color_rotation(self) -> None:
        """Clicking one face of a multicolored cube locks the entire cube and survives color changes."""
        tracker = TargetTracker()

        def _make_lateral_view(left_bgr: tuple[int, int, int], right_bgr: tuple[int, int, int]) -> np.ndarray:
            frame = np.full((240, 320, 3), 232, dtype=np.uint8)
            cv2.rectangle(frame, (110, 70), (160, 170), left_bgr, -1)
            cv2.rectangle(frame, (160, 70), (210, 170), right_bgr, -1)
            return cv2.GaussianBlur(frame, (5, 5), sigmaX=1.2)

        # Start showing Red + Green lateral faces; click strictly inside the Red left half (130, 120).
        f0 = _make_lateral_view((40, 40, 220), (45, 195, 60))
        locked = tracker.select_point(f0, 130.0 / 320.0, 120.0 / 240.0)
        self.assertTrue(locked["locked"])
        bx, by, bw, bh = locked["bbox"]
        # Should encompass both halves (~100px wide out of 320px => bw >= 0.28).
        self.assertGreaterEqual(bw, 0.28)
        self.assertGreaterEqual(bh, 0.35)

        # Rotate through completely different lateral face colors (Green+Blue, Blue+Yellow, Yellow+Red).
        views = [
            _make_lateral_view((45, 195, 60), (220, 90, 35)),
            _make_lateral_view((220, 90, 35), (35, 215, 235)),
            _make_lateral_view((35, 215, 235), (40, 40, 220)),
            _make_lateral_view((40, 40, 220), (45, 195, 60)),
        ]
        for v in views:
            res = tracker.update(v)
            assert res is not None
            self.assertEqual(res["status"], "locked")
            cx = res["bbox"][0] + res["bbox"][2] * 0.5
            self.assertAlmostEqual(cx, 0.5, delta=0.10)

    def test_multicolor_object_locks_cleanly_against_cluttered_room_background(self) -> None:
        """Locks cleanly onto a multicolored cube even with dark desk + bright wall background."""
        tracker = TargetTracker()

        def _cluttered_view(left_bgr: tuple[int, int, int], right_bgr: tuple[int, int, int]) -> np.ndarray:
            frame = np.full((240, 320, 3), 210, dtype=np.uint8)  # light neutral wall
            frame[150:, :] = (75, 78, 82)  # dark neutral desk
            cv2.rectangle(frame, (0, 0), (60, 150), (45, 45, 48), -1)  # dark monitor on left
            cv2.rectangle(frame, (115, 75), (160, 165), left_bgr, -1)
            cv2.rectangle(frame, (160, 75), (205, 165), right_bgr, -1)
            return cv2.GaussianBlur(frame, (5, 5), sigmaX=1.2)

        f0 = _cluttered_view((40, 40, 220), (45, 195, 60))
        locked = tracker.select_point(f0, 135.0 / 320.0, 120.0 / 240.0)
        self.assertTrue(locked["locked"])
        _, _, bw, bh = locked["bbox"]
        # Must isolate the cube (~90px wide, ~90px tall), NOT swallow the desk or monitor.
        self.assertGreaterEqual(bw, 0.24)
        self.assertLessEqual(bw, 0.50)
        self.assertGreaterEqual(bh, 0.30)
        self.assertLessEqual(bh, 0.58)

        # Rotate to Yellow + Blue and verify lock holds cleanly on the cube.
        res = tracker.update(_cluttered_view((35, 215, 235), (220, 90, 35)))
        assert res is not None
        self.assertEqual(res["status"], "locked")
        self.assertLessEqual(res["bbox"][2], 0.50)


if __name__ == "__main__":
    unittest.main()
