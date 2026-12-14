from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

import cv2
import numpy as np

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.scan_manager import ScanSessionManager, assess_image_quality  # noqa: E402


class ScanManagerTests(unittest.TestCase):
    def _sharp_checkerboard(self) -> np.ndarray:
        img = np.full((240, 320, 3), 120, dtype=np.uint8)
        for y in range(0, 240, 16):
            for x in range(0, 320, 16):
                if ((x // 16) + (y // 16)) % 2 == 0:
                    img[y : y + 16, x : x + 16] = 200
                else:
                    img[y : y + 16, x : x + 16] = 60
        return img

    def test_blur_exposure_and_duplicate_detection(self) -> None:
        sharp = self._sharp_checkerboard()
        q1, small1 = assess_image_quality(sharp)
        self.assertFalse(q1.is_blurry)
        self.assertEqual(q1.exposure_status, "good")
        self.assertFalse(q1.is_duplicate)
        self.assertEqual(q1.quality_grade, "good")

        # Same image again triggers duplicate warning without discarding.
        q_dup, _ = assess_image_quality(sharp, prev_gray_small=small1)
        self.assertTrue(q_dup.is_duplicate)
        self.assertEqual(q_dup.quality_grade, "warning")

        # Heavily blurred image triggers blur warning.
        blurry = cv2.GaussianBlur(sharp, (31, 31), 0)
        q_blur, _ = assess_image_quality(blurry)
        self.assertTrue(q_blur.is_blurry)
        self.assertEqual(q_blur.quality_grade, "poor")

        # Very dark image triggers underexposed warning.
        dark = np.full((240, 320, 3), 12, dtype=np.uint8)
        q_dark, _ = assess_image_quality(dark)
        self.assertEqual(q_dark.exposure_status, "underexposed")

    def test_session_capture_delete_and_finish_persistence(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            session_dir = Path(tmp) / "scan_001"
            mgr = ScanSessionManager()
            started = mgr.start_session(session_dir, "scan_001", "manual_photogrammetry")
            self.assertEqual(started["scan_id"], "scan_001")

            f1 = mgr.capture_frame(self._sharp_checkerboard())
            self.assertTrue(Path(f1["image_path"]).exists())
            self.assertTrue(Path(f1["thumbnail_path"]).exists())
            self.assertEqual(f1["capture_count"], 1)

            f2 = mgr.capture_frame(self._sharp_checkerboard())
            self.assertEqual(f2["capture_count"], 2)
            self.assertTrue(f2["is_duplicate"])

            deleted = mgr.delete_frame(f1["frame_id"])
            self.assertEqual(deleted["capture_count"], 1)
            self.assertFalse(Path(f1["image_path"]).exists())

            finished = mgr.finish_session()
            self.assertEqual(finished["frame_count"], 1)
            meta = json.loads((session_dir / "metadata.json").read_text(encoding="utf-8"))
            self.assertEqual(meta["status"], "completed")
            self.assertEqual(meta["image_count"], 1)


if __name__ == "__main__":
    unittest.main()
