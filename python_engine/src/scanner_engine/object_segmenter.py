"""Foreground object segmentation and silhouette mask validation for single-camera 3D scanning.

Provides:
1. Optional Ultralytics YOLO segmentation when `ultralytics` and local weights are installed.
2. Calibrated empty-turntable background subtraction + morphological/GrabCut refinement
   (highest accuracy for a fixed USB webcam with a rotating turntable).
3. Automatic OpenCV GrabCut + LAB/HSV border-foreground fallback when no background reference
   or YOLO weights are present.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

import cv2
import numpy as np


@dataclass
class SegmentationResult:
    mask: np.ndarray  # HxW uint8 binary mask (0 = background, 255 = object)
    valid: bool
    method: str
    area_ratio: float
    bbox_norm: list[float] | None  # [x, y, w, h] in [0, 1]
    centroid_norm: list[float] | None  # [cx, cy] in [0, 1]
    touches_border: bool
    warnings: list[str] = field(default_factory=list)

    def metadata_dict(self) -> dict[str, Any]:
        return {
            "valid": self.valid,
            "method": self.method,
            "area_ratio": round(float(self.area_ratio), 5),
            "bbox_norm": [round(float(v), 4) for v in self.bbox_norm] if self.bbox_norm else None,
            "centroid_norm": (
                [round(float(v), 4) for v in self.centroid_norm] if self.centroid_norm else None
            ),
            "touches_border": self.touches_border,
            "warnings": list(self.warnings),
        }


def _keep_primary_component(
    binary_mask: np.ndarray,
    roi_center_px: tuple[float, float] | None = None,
) -> np.ndarray:
    """Keeps the primary foreground component nearest the ROI center and fills internal holes."""
    num_labels, labels, stats, centroids = cv2.connectedComponentsWithStats(
        (binary_mask > 127).astype(np.uint8), connectivity=8
    )
    if num_labels <= 1:
        return np.zeros_like(binary_mask, dtype=np.uint8)

    h, w = binary_mask.shape[:2]
    cx_ref, cy_ref = roi_center_px if roi_center_px is not None else (w * 0.5, h * 0.5)
    diag = float(np.hypot(w, h)) or 1.0
    min_area = max(32, int(0.002 * w * h))

    best_label = -1
    best_score = -1.0
    for lbl in range(1, num_labels):
        area = float(stats[lbl, cv2.CC_STAT_AREA])
        if area < min_area:
            continue
        cx, cy = float(centroids[lbl, 0]), float(centroids[lbl, 1])
        dist_penalty = float(np.hypot(cx - cx_ref, cy - cy_ref)) / diag
        score = area * max(0.15, 1.0 - 1.2 * dist_penalty)
        if score > best_score:
            best_score = score
            best_label = lbl

    if best_label < 0:
        return np.zeros_like(binary_mask, dtype=np.uint8)

    cleaned = np.where(labels == best_label, 255, 0).astype(np.uint8)

    # Fill interior holes so the silhouette represents the solid outer contour cleanly.
    contours, _ = cv2.findContours(cleaned, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    filled = np.zeros_like(cleaned)
    if contours:
        largest = max(contours, key=cv2.contourArea)
        cv2.drawContours(filled, [largest], -1, 255, thickness=cv2.FILLED)
    return filled


def validate_mask(
    mask: np.ndarray,
    method: str,
    min_area_ratio: float = 0.008,
    max_area_ratio: float = 0.85,
    border_margin: int = 2,
) -> SegmentationResult:
    """Validates a binary uint8 silhouette mask and extracts geometry diagnostics."""
    if mask is None or mask.size == 0 or mask.ndim != 2:
        empty = np.zeros((1, 1), dtype=np.uint8)
        return SegmentationResult(
            mask=empty,
            valid=False,
            method=method,
            area_ratio=0.0,
            bbox_norm=None,
            centroid_norm=None,
            touches_border=False,
            warnings=["Empty or invalid segmentation mask"],
        )

    binary = ((mask > 127).astype(np.uint8)) * 255
    h, w = binary.shape[:2]
    total_px = float(max(h * w, 1))
    fg_px = float(np.count_nonzero(binary))
    area_ratio = fg_px / total_px

    warnings: list[str] = []
    valid = True
    if area_ratio < min_area_ratio:
        valid = False
        warnings.append(
            f"Segmented object too small ({area_ratio * 100:.2f}% < {min_area_ratio * 100:.1f}%)"
        )
    elif area_ratio > max_area_ratio:
        valid = False
        warnings.append(
            f"Segmented region covers too much of frame ({area_ratio * 100:.1f}% > {max_area_ratio * 100:.0f}%)"
        )

    ys, xs = np.nonzero(binary)
    if len(xs) == 0:
        return SegmentationResult(
            mask=binary,
            valid=False,
            method=method,
            area_ratio=0.0,
            bbox_norm=None,
            centroid_norm=None,
            touches_border=False,
            warnings=warnings or ["No foreground pixels found"],
        )

    x0, x1 = int(xs.min()), int(xs.max())
    y0, y1 = int(ys.min()), int(ys.max())
    bbox_norm = [
        x0 / float(w),
        y0 / float(h),
        (x1 - x0 + 1) / float(w),
        (y1 - y0 + 1) / float(h),
    ]
    centroid_norm = [float(xs.mean()) / float(w), float(ys.mean()) / float(h)]

    touches_border = (
        x0 <= border_margin
        or y0 <= border_margin
        or x1 >= (w - 1 - border_margin)
        or y1 >= (h - 1 - border_margin)
    )
    if touches_border:
        warnings.append("Object silhouette touches image border — consider zooming out or recentering")

    return SegmentationResult(
        mask=binary,
        valid=valid,
        method=method,
        area_ratio=area_ratio,
        bbox_norm=bbox_norm,
        centroid_norm=centroid_norm,
        touches_border=touches_border,
        warnings=warnings,
    )


def save_mask_png(mask: np.ndarray, dest: Path) -> Path:
    """Writes a single-channel 8-bit binary PNG mask (0/255)."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    binary = ((mask > 127).astype(np.uint8)) * 255
    ok = cv2.imwrite(str(dest), binary)
    if not ok or not dest.exists():
        raise RuntimeError(f"Failed to save segmentation mask '{dest}'")
    return dest


class ObjectSegmenter:
    """Pluggable foreground segmenter with background-diff, OpenCV GrabCut, and optional YOLO-seg."""

    def __init__(self, yolo_weights_path: str | Path | None = None) -> None:
        self._bg_lab: np.ndarray | None = None
        self._bg_shape: tuple[int, int] | None = None
        self._yolo_model: Any = None
        self._yolo_available: bool = False
        self._try_load_local_yolo(yolo_weights_path)

    def _try_load_local_yolo(self, weights_path: str | Path | None) -> None:
        if weights_path is None:
            return
        wpath = Path(weights_path)
        if not wpath.is_file():
            return
        try:
            from ultralytics import YOLO  # type: ignore[import-not-found]

            self._yolo_model = YOLO(str(wpath))
            self._yolo_available = True
        except Exception:
            self._yolo_model = None
            self._yolo_available = False

    @property
    def has_background_reference(self) -> bool:
        return self._bg_lab is not None

    @property
    def has_yolo_seg(self) -> bool:
        return self._yolo_available and self._yolo_model is not None

    def set_background_reference(self, bgr_frame: np.ndarray) -> dict[str, Any]:
        """Stores an empty-turntable reference frame in LAB space for clean silhouette carving."""
        smooth = cv2.GaussianBlur(bgr_frame, (5, 5), 0)
        self._bg_lab = cv2.cvtColor(smooth, cv2.COLOR_BGR2LAB).astype(np.float32)
        h, w = bgr_frame.shape[:2]
        self._bg_shape = (h, w)
        return {"has_background_reference": True, "width": int(w), "height": int(h)}

    def clear_background_reference(self) -> None:
        self._bg_lab = None
        self._bg_shape = None

    def segment(
        self,
        bgr_frame: np.ndarray,
        roi_bbox: list[float] | None = None,
        use_grabcut: bool = True,
    ) -> SegmentationResult:
        """Generates and validates a binary foreground silhouette mask for `bgr_frame`."""
        h, w = bgr_frame.shape[:2]
        roi_center: tuple[float, float] | None = None
        if roi_bbox and len(roi_bbox) == 4:
            roi_center = (
                (roi_bbox[0] + roi_bbox[2] * 0.5) * w,
                (roi_bbox[1] + roi_bbox[3] * 0.5) * h,
            )

        # 1. Optional local YOLO segmentation (never downloads weights automatically).
        if self.has_yolo_seg:
            yolo_mask = self._segment_yolo(bgr_frame, roi_center)
            if yolo_mask is not None:
                res = validate_mask(yolo_mask, method="yolo_seg")
                if res.valid:
                    return res

        # 2. Calibrated empty-turntable background subtraction (best for fixed camera).
        if self._bg_lab is not None and self._bg_shape == (h, w):
            bg_mask = self._segment_background_diff(bgr_frame, roi_bbox, roi_center)
            res = validate_mask(bg_mask, method="background_diff")
            if res.valid:
                return res

        # 3. OpenCV GrabCut inside locked ROI or centered region, with LAB border fallback.
        if use_grabcut:
            gc_mask = self._segment_grabcut(bgr_frame, roi_bbox, roi_center)
            res = validate_mask(gc_mask, method="opencv_grabcut")
            if res.valid:
                return res

        fallback_mask = self._segment_border_foreground(bgr_frame, roi_bbox, roi_center)
        return validate_mask(fallback_mask, method="opencv_border_fg")

    def _segment_yolo(
        self,
        bgr_frame: np.ndarray,
        roi_center: tuple[float, float] | None,
    ) -> np.ndarray | None:
        try:
            results = self._yolo_model.predict(bgr_frame, verbose=False)
            if not results or results[0].masks is None:
                return None
            h, w = bgr_frame.shape[:2]
            masks_data = results[0].masks.data.cpu().numpy()
            if len(masks_data) == 0:
                return None
            cx_ref, cy_ref = roi_center if roi_center is not None else (w * 0.5, h * 0.5)
            best_mask = None
            best_score = -1.0
            for raw in masks_data:
                resized = cv2.resize(raw.astype(np.float32), (w, h), interpolation=cv2.INTER_LINEAR)
                binary = (resized > 0.5).astype(np.uint8) * 255
                ys, xs = np.nonzero(binary)
                if len(xs) == 0:
                    continue
                dist = float(np.hypot(xs.mean() - cx_ref, ys.mean() - cy_ref)) / max(
                    float(np.hypot(w, h)), 1.0
                )
                score = float(len(xs)) * max(0.1, 1.0 - dist)
                if score > best_score:
                    best_score = score
                    best_mask = binary
            if best_mask is None:
                return None
            return _keep_primary_component(best_mask, roi_center)
        except Exception:
            return None

    def _segment_background_diff(
        self,
        bgr_frame: np.ndarray,
        roi_bbox: list[float] | None,
        roi_center: tuple[float, float] | None,
    ) -> np.ndarray:
        assert self._bg_lab is not None
        h, w = bgr_frame.shape[:2]
        smooth = cv2.GaussianBlur(bgr_frame, (5, 5), 0)
        lab = cv2.cvtColor(smooth, cv2.COLOR_BGR2LAB).astype(np.float32)

        # Downweight luminance slightly to resist mild cast shadows on the turntable.
        diff = (lab - self._bg_lab) * np.array([0.65, 1.25, 1.25], dtype=np.float32)
        dist = np.linalg.norm(diff, axis=2)

        fg = (dist > 18.0).astype(np.uint8) * 255
        if roi_bbox and len(roi_bbox) == 4:
            x0, y0, x1, y1 = _padded_roi_px(roi_bbox, w, h, pad=0.18)
            roi_mask = np.zeros_like(fg)
            roi_mask[y0:y1, x0:x1] = 255
            fg = cv2.bitwise_and(fg, roi_mask)

        k_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (9, 9))
        k_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
        fg = cv2.morphologyEx(fg, cv2.MORPH_CLOSE, k_close)
        fg = cv2.morphologyEx(fg, cv2.MORPH_OPEN, k_open)
        return _keep_primary_component(fg, roi_center)

    def _segment_grabcut(
        self,
        bgr_frame: np.ndarray,
        roi_bbox: list[float] | None,
        roi_center: tuple[float, float] | None,
    ) -> np.ndarray:
        h, w = bgr_frame.shape[:2]
        # Run GrabCut at capped working resolution for speed (<60 ms), then upscale mask.
        scale = min(1.0, 400.0 / max(w, 1))
        sw = max(64, int(round(w * scale)))
        sh = max(64, int(round(h * scale)))
        small = cv2.resize(bgr_frame, (sw, sh), interpolation=cv2.INTER_AREA)

        if roi_bbox and len(roi_bbox) == 4:
            x0, y0, x1, y1 = _padded_roi_px(roi_bbox, sw, sh, pad=0.06)
        else:
            x0, y0 = int(sw * 0.12), int(sh * 0.08)
            x1, y1 = int(sw * 0.88), int(sh * 0.92)

        rw = max(12, min(sw - 2, x1 - x0))
        rh = max(12, min(sh - 2, y1 - y0))
        x0 = max(1, min(sw - rw - 1, x0))
        y0 = max(1, min(sh - rh - 1, y0))

        gc_mask = np.zeros((sh, sw), dtype=np.uint8)
        bgd_model = np.zeros((1, 65), dtype=np.float64)
        fgd_model = np.zeros((1, 65), dtype=np.float64)
        try:
            cv2.grabCut(
                small,
                gc_mask,
                (x0, y0, rw, rh),
                bgd_model,
                fgd_model,
                iterCount=3,
                mode=cv2.GC_INIT_WITH_RECT,
            )
            fg_small = np.where(
                (gc_mask == cv2.GC_FGD) | (gc_mask == cv2.GC_PR_FGD), 255, 0
            ).astype(np.uint8)
        except cv2.error:
            return np.zeros((h, w), dtype=np.uint8)

        k_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (7, 7))
        k_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
        fg_small = cv2.morphologyEx(fg_small, cv2.MORPH_CLOSE, k_close)
        fg_small = cv2.morphologyEx(fg_small, cv2.MORPH_OPEN, k_open)
        small_center = (
            (roi_center[0] * scale, roi_center[1] * scale) if roi_center is not None else None
        )
        fg_small = _keep_primary_component(fg_small, small_center)
        full_mask = cv2.resize(fg_small, (w, h), interpolation=cv2.INTER_NEAREST)
        return ((full_mask > 127).astype(np.uint8)) * 255

    def _segment_border_foreground(
        self,
        bgr_frame: np.ndarray,
        roi_bbox: list[float] | None,
        roi_center: tuple[float, float] | None,
    ) -> np.ndarray:
        h, w = bgr_frame.shape[:2]
        smooth = cv2.GaussianBlur(bgr_frame, (5, 5), 0)
        lab = cv2.cvtColor(smooth, cv2.COLOR_BGR2LAB).astype(np.float32)
        hsv = cv2.cvtColor(smooth, cv2.COLOR_BGR2HSV)
        sat = hsv[:, :, 1]

        bw = max(6, w // 14)
        bh = max(6, h // 14)
        border = np.concatenate(
            [
                lab[:bh, :, :].reshape(-1, 3),
                lab[h - bh :, :, :].reshape(-1, 3),
                lab[:, :bw, :].reshape(-1, 3),
                lab[:, w - bw :, :].reshape(-1, 3),
            ],
            axis=0,
        )
        bg_med = np.median(border, axis=0)
        diff = (lab - bg_med) * np.array([0.55, 1.25, 1.25], dtype=np.float32)
        dist = np.linalg.norm(diff, axis=2)

        fg = ((dist > 20.0) | ((sat >= 55) & (dist > 12.0))).astype(np.uint8) * 255
        if roi_bbox and len(roi_bbox) == 4:
            x0, y0, x1, y1 = _padded_roi_px(roi_bbox, w, h, pad=0.14)
            roi_mask = np.zeros_like(fg)
            roi_mask[y0:y1, x0:x1] = 255
            fg = cv2.bitwise_and(fg, roi_mask)

        k_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (9, 9))
        k_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
        fg = cv2.morphologyEx(fg, cv2.MORPH_CLOSE, k_close)
        fg = cv2.morphologyEx(fg, cv2.MORPH_OPEN, k_open)
        return _keep_primary_component(fg, roi_center)


def _padded_roi_px(
    roi_bbox: list[float], width: int, height: int, pad: float
) -> tuple[int, int, int, int]:
    nx, ny, nw, nh = roi_bbox
    px = nw * pad
    py = nh * pad
    x0 = max(0, int(round((nx - px) * width)))
    y0 = max(0, int(round((ny - py) * height)))
    x1 = min(width, int(round((nx + nw + px) * width)))
    y1 = min(height, int(round((ny + nh + py) * height)))
    return x0, y0, x1, y1


def summary_dict(result: SegmentationResult) -> dict[str, Any]:
    return asdict(result) if False else result.metadata_dict()
