from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import cv2
import numpy as np

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.object_segmenter import (  # noqa: E402
    ObjectSegmenter,
    save_mask_png,
    validate_mask,
)


class ObjectSegmenterTests(unittest.TestCase):
    def _make_scene(self) -> tuple[np.ndarray, np.ndarray]:
        bg = np.full((240, 320, 3), (225, 225, 225), dtype=np.uint8)
        frame = bg.copy()
        cv2.rectangle(frame, (110, 60), (210, 190), (40, 80, 210), thickness=-1)
        return bg, frame

    def test_background_reference_segmentation_produces_clean_mask(self) -> None:
        bg, frame = self._make_scene()
        seg = ObjectSegmenter()
        seg.set_background_reference(bg)
        self.assertTrue(seg.has_background_reference)

        res = seg.segment(frame, roi_bbox=[0.3, 0.2, 0.4, 0.65])
        self.assertTrue(res.valid)
        self.assertEqual(res.method, "background_diff")
        self.assertFalse(res.touches_border)
        self.assertGreater(res.area_ratio, 0.10)
        self.assertLess(res.area_ratio, 0.25)

    def test_grabcut_fallback_segments_without_background_reference(self) -> None:
        _, frame = self._make_scene()
        seg = ObjectSegmenter()
        res = seg.segment(frame, roi_bbox=[0.28, 0.18, 0.44, 0.68])
        self.assertTrue(res.valid)
        self.assertIn(res.method, ("opencv_grabcut", "opencv_border_fg"))
        self.assertGreater(res.area_ratio, 0.08)

    def test_validate_mask_detects_empty_and_border_clipping(self) -> None:
        empty = np.zeros((100, 100), dtype=np.uint8)
        res_empty = validate_mask(empty, method="test")
        self.assertFalse(res_empty.valid)

        clipped = np.zeros((100, 100), dtype=np.uint8)
        clipped[0:50, 20:80] = 255
        res_clip = validate_mask(clipped, method="test")
        self.assertTrue(res_clip.valid)
        self.assertTrue(res_clip.touches_border)

    def test_save_mask_png_roundtrip(self) -> None:
        mask = np.zeros((64, 64), dtype=np.uint8)
        mask[16:48, 16:48] = 255
        with tempfile.TemporaryDirectory() as tmp:
            path = save_mask_png(mask, Path(tmp) / "masks" / "000.png")
            loaded = cv2.imread(str(path), cv2.IMREAD_GRAYSCALE)
            self.assertIsNotNone(loaded)
            self.assertTrue(np.array_equal(loaded, mask))


if __name__ == "__main__":
    unittest.main()
