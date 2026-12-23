"""Camera intrinsic and single-axis turntable calibration utilities.

Supports:
- Standard OpenCV chessboard intrinsic calibration (`calibrate_from_chessboard_images`).
- Silhouette-based estimation of the projected vertical turntable rotation axis (`rotation_axis_u`).
- Explicit nominal pinhole defaults with `calibrated=False` so metric accuracy is never overstated.
"""

from __future__ import annotations

import datetime
import json
import math
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import cv2
import numpy as np


@dataclass
class CameraCalibration:
    image_width: int
    image_height: int
    fx: float
    fy: float
    cx: float
    cy: float
    dist_coeffs: list[float]
    camera_distance_m: float = 0.45
    camera_elevation_deg: float = 0.0
    rotation_axis_u: float = 0.5  # Normalized x-coordinate [0, 1] of vertical rotation axis
    turntable_base_v: float = 0.80  # Normalized y-coordinate [0, 1] of turntable top surface
    rotation_direction: int = 1  # +1 CW, -1 CCW
    calibrated: bool = False
    calibration_method: str = "nominal_default"
    reprojection_error_px: float | None = None
    updated_utc: str = ""

    def intrinsic_matrix(self) -> np.ndarray:
        return np.array(
            [
                [self.fx, 0.0, self.cx],
                [0.0, self.fy, self.cy],
                [0.0, 0.0, 1.0],
            ],
            dtype=np.float64,
        )

    def scaled_for_size(self, width: int, height: int) -> "CameraCalibration":
        if width == self.image_width and height == self.image_height:
            return self
        sx = float(width) / max(float(self.image_width), 1.0)
        sy = float(height) / max(float(self.image_height), 1.0)
        return CameraCalibration(
            image_width=int(width),
            image_height=int(height),
            fx=self.fx * sx,
            fy=self.fy * sy,
            cx=self.cx * sx,
            cy=self.cy * sy,
            dist_coeffs=list(self.dist_coeffs),
            camera_distance_m=self.camera_distance_m,
            camera_elevation_deg=self.camera_elevation_deg,
            rotation_axis_u=self.rotation_axis_u,
            turntable_base_v=self.turntable_base_v,
            rotation_direction=self.rotation_direction,
            calibrated=self.calibrated,
            calibration_method=self.calibration_method,
            reprojection_error_px=self.reprojection_error_px,
            updated_utc=self.updated_utc,
        )

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    @classmethod
    def from_dict(cls, raw: dict[str, Any]) -> "CameraCalibration":
        return cls(
            image_width=int(raw["image_width"]),
            image_height=int(raw["image_height"]),
            fx=float(raw["fx"]),
            fy=float(raw["fy"]),
            cx=float(raw["cx"]),
            cy=float(raw["cy"]),
            dist_coeffs=[float(v) for v in raw.get("dist_coeffs", [0.0, 0.0, 0.0, 0.0, 0.0])],
            camera_distance_m=float(raw.get("camera_distance_m", 0.45)),
            camera_elevation_deg=float(raw.get("camera_elevation_deg", 0.0)),
            rotation_axis_u=float(raw.get("rotation_axis_u", 0.5)),
            turntable_base_v=float(raw.get("turntable_base_v", 0.80)),
            rotation_direction=1 if int(raw.get("rotation_direction", 1)) >= 0 else -1,
            calibrated=bool(raw.get("calibrated", False)),
            calibration_method=str(raw.get("calibration_method", "nominal_default")),
            reprojection_error_px=(
                float(raw["reprojection_error_px"])
                if raw.get("reprojection_error_px") is not None
                else None
            ),
            updated_utc=str(raw.get("updated_utc", "")),
        )


def default_calibration(
    width: int = 1280,
    height: int = 720,
    horizontal_fov_deg: float = 60.0,
    camera_distance_m: float = 0.45,
) -> CameraCalibration:
    """Returns a nominal pinhole calibration (marked calibrated=False)."""
    fov_rad = math.radians(max(20.0, min(120.0, float(horizontal_fov_deg))))
    fx = (0.5 * float(width)) / math.tan(0.5 * fov_rad)
    return CameraCalibration(
        image_width=int(width),
        image_height=int(height),
        fx=round(fx, 3),
        fy=round(fx, 3),
        cx=round(width * 0.5, 3),
        cy=round(height * 0.5, 3),
        dist_coeffs=[0.0, 0.0, 0.0, 0.0, 0.0],
        camera_distance_m=float(camera_distance_m),
        camera_elevation_deg=0.0,
        rotation_axis_u=0.5,
        turntable_base_v=0.80,
        rotation_direction=1,
        calibrated=False,
        calibration_method="nominal_default",
        reprojection_error_px=None,
        updated_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    )


def estimate_turntable_axis_from_masks(
    masks: list[np.ndarray],
) -> tuple[float, float, float]:
    """Estimates normalized (rotation_axis_u, object_center_v, turntable_base_v) from masks.

    Because an object rotating 360° around a vertical axis sweeps symmetrically left/right of the
    axis projection, the midpoint between the left-most and right-most silhouette centroids (and
    median of bounding-box centers) provides a robust estimate of `rotation_axis_u`.
    """
    centers_u: list[float] = []
    centers_v: list[float] = []
    bottoms_v: list[float] = []

    for mask in masks:
        if mask is None or mask.size == 0:
            continue
        h, w = mask.shape[:2]
        ys, xs = np.nonzero(mask > 127)
        if len(xs) < 20:
            continue
        x0, x1 = float(xs.min()), float(xs.max())
        y0, y1 = float(ys.min()), float(ys.max())
        centers_u.append(0.5 * (x0 + x1) / float(w))
        centers_v.append(0.5 * (y0 + y1) / float(h))
        bottoms_v.append(y1 / float(h))

    if not centers_u:
        return (0.5, 0.5, 0.80)

    axis_u = float(0.5 * (min(centers_u) + max(centers_u)))
    # Blend midpoint with median to resist a single outlier mask.
    axis_u = float(np.clip(0.5 * axis_u + 0.5 * float(np.median(centers_u)), 0.15, 0.85))
    center_v = float(np.clip(float(np.median(centers_v)), 0.15, 0.85))
    base_v = float(np.clip(float(np.percentile(bottoms_v, 90)), 0.25, 0.98))
    return (round(axis_u, 4), round(center_v, 4), round(base_v, 4))


def calibrate_from_chessboard_images(
    image_paths: list[str | Path],
    board_size: tuple[int, int] = (9, 6),
    square_size_m: float = 0.025,
    camera_distance_m: float = 0.45,
) -> CameraCalibration:
    """Computes OpenCV pinhole intrinsics & distortion from chessboard calibration images."""
    cols, rows = int(board_size[0]), int(board_size[1])
    objp = np.zeros((rows * cols, 3), dtype=np.float32)
    objp[:, :2] = np.mgrid[0:cols, 0:rows].T.reshape(-1, 2) * float(square_size_m)

    objpoints: list[np.ndarray] = []
    imgpoints: list[np.ndarray] = []
    img_size: tuple[int, int] | None = None
    criteria = (cv2.TERM_CRITERIA_EPS + cv2.TERM_CRITERIA_MAX_ITER, 30, 0.001)

    for raw_path in image_paths:
        img = cv2.imread(str(raw_path))
        if img is None:
            continue
        gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
        h, w = gray.shape[:2]
        img_size = (w, h)
        found, corners = cv2.findChessboardCorners(gray, (cols, rows), None)
        if found and corners is not None:
            refined = cv2.cornerSubPix(gray, corners, (11, 11), (-1, -1), criteria)
            objpoints.append(objp)
            imgpoints.append(refined)

    if len(objpoints) < 3 or img_size is None:
        raise RuntimeError(
            f"Chessboard ({cols}x{rows}) detected in only {len(objpoints)} image(s); at least 3 valid views are required."
        )

    rms, mtx, dist, _, _ = cv2.calibrateCamera(objpoints, imgpoints, img_size, None, None)
    return CameraCalibration(
        image_width=img_size[0],
        image_height=img_size[1],
        fx=round(float(mtx[0, 0]), 4),
        fy=round(float(mtx[1, 1]), 4),
        cx=round(float(mtx[0, 2]), 4),
        cy=round(float(mtx[1, 2]), 4),
        dist_coeffs=[round(float(v), 6) for v in dist.ravel()[:5]],
        camera_distance_m=float(camera_distance_m),
        camera_elevation_deg=0.0,
        rotation_axis_u=round(float(mtx[0, 2]) / float(img_size[0]), 4),
        turntable_base_v=0.80,
        rotation_direction=1,
        calibrated=True,
        calibration_method="chessboard",
        reprojection_error_px=round(float(rms), 4),
        updated_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    )


def save_calibration(calib: CameraCalibration, path: str | Path) -> Path:
    dest = Path(path)
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps(calib.to_dict(), indent=2), encoding="utf-8")
    return dest


def load_calibration(path: str | Path) -> CameraCalibration | None:
    src = Path(path)
    if not src.is_file():
        return None
    raw = json.loads(src.read_text(encoding="utf-8"))
    return CameraCalibration.from_dict(raw)
