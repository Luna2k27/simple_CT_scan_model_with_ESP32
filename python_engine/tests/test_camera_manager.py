from __future__ import annotations

import io
import json
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.camera_manager import (  # noqa: E402
    FRAME_HEADER,
    CameraDescriptor,
    parse_device_id,
    select_sharpest_frame,
)
from scanner_engine.worker import run_worker  # noqa: E402


class CameraManagerTests(unittest.TestCase):
    def test_parse_device_id(self) -> None:
        label, _, idx = parse_device_id("dshow:1")
        self.assertEqual(label, "DirectShow")
        self.assertEqual(idx, 1)

        label, _, idx = parse_device_id("msmf:0")
        self.assertEqual(label, "Media Foundation")
        self.assertEqual(idx, 0)

        with self.assertRaises(ValueError):
            parse_device_id("invalid")

    def test_detect_cameras_via_worker_protocol(self) -> None:
        mocked = [
            CameraDescriptor(
                device_id="dshow:0",
                index=0,
                name="USB2.0 HD UVC WebCam [DirectShow #0]",
                backend="DirectShow",
                backend_id=700,
                vid=0x3277,
                pid=0x0036,
            )
        ]
        requests = "\n".join(
            [
                json.dumps(
                    {
                        "id": "cam-1",
                        "command": "detect_cameras",
                        "protocol_version": "1.0",
                        "payload": {},
                    }
                ),
                json.dumps(
                    {
                        "id": "stop-1",
                        "command": "shutdown",
                        "protocol_version": "1.0",
                        "payload": {},
                    }
                ),
            ]
        )
        stdin = io.StringIO(requests + "\n")
        stdout = io.StringIO()

        with patch("scanner_engine.worker.discover_cameras", return_value=mocked):
            rc = run_worker(stdin=stdin, stdout=stdout)

        self.assertEqual(rc, 0)
        lines = [json.loads(line) for line in stdout.getvalue().strip().splitlines()]
        self.assertEqual(len(lines), 2)
        self.assertTrue(lines[0]["ok"])
        self.assertEqual(lines[0]["event"], "cameras_detected")
        cams = lines[0]["payload"]["cameras"]
        self.assertEqual(len(cams), 1)
        self.assertEqual(cams[0]["device_id"], "dshow:0")

    def test_frame_header_packing_size(self) -> None:
        packed = FRAME_HEADER.pack(1280, 720, 1280 * 720 * 3)
        self.assertEqual(len(packed), 12)
        w, h, nbytes = FRAME_HEADER.unpack(packed)
        self.assertEqual((w, h, nbytes), (1280, 720, 1280 * 720 * 3))

    def test_select_sharpest_frame_picks_crisp_image(self) -> None:
        import cv2
        import numpy as np

        sharp = np.zeros((160, 160, 3), dtype=np.uint8)
        for y in range(20, 140, 12):
            for x in range(20, 140, 12):
                if ((x + y) // 12) % 2 == 0:
                    sharp[y : y + 12, x : x + 12] = 255
        blurry = cv2.GaussianBlur(sharp, (15, 15), 5.0)
        very_blurry = cv2.GaussianBlur(sharp, (25, 25), 9.0)

        best, best_score, scores = select_sharpest_frame([very_blurry, sharp, blurry])
        self.assertEqual(len(scores), 3)
        self.assertEqual(best_score, max(scores))
        self.assertTrue(np.array_equal(best, sharp))


if __name__ == "__main__":
    unittest.main()
