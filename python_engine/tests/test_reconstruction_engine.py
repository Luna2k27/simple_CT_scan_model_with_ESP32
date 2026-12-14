from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.reconstruction_engine import (  # noqa: E402
    _process_point_cloud_and_mesh,
    validate_scan_dataset,
)


class ReconstructionEngineTests(unittest.TestCase):
    def test_rejects_dataset_with_too_few_images(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            scan_dir = Path(tmp) / "scan_empty"
            (scan_dir / "images").mkdir(parents=True)
            with self.assertRaises(RuntimeError):
                validate_scan_dataset(scan_dir)

    def test_open3d_point_cloud_and_poisson_mesh_pipeline(self) -> None:
        import open3d as o3d

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            # Sample points on a unit sphere so Poisson surface reconstruction produces a real mesh.
            rng = np.random.default_rng(42)
            pts = rng.normal(size=(300, 3))
            pts /= np.linalg.norm(pts, axis=1, keepdims=True)
            colors = np.clip((pts + 1.0) * 0.5, 0.0, 1.0)

            raw_ply = root / "raw.ply"
            pcd = o3d.geometry.PointCloud()
            pcd.points = o3d.utility.Vector3dVector(pts)
            pcd.colors = o3d.utility.Vector3dVector(colors)
            o3d.io.write_point_cloud(str(raw_ply), pcd)

            stats = _process_point_cloud_and_mesh(
                raw_ply=raw_ply,
                clean_ply=root / "clean.ply",
                mesh_ply=root / "model.ply",
                mesh_obj=root / "model.obj",
                mesh_method="poisson",
            )
            self.assertGreater(stats["point_count"], 100)
            self.assertGreater(stats["triangle_count"], 50)
            self.assertTrue((root / "clean.ply").exists())
            self.assertTrue((root / "model.ply").exists())
            self.assertTrue((root / "model.obj").exists())


if __name__ == "__main__":
    unittest.main()
