"""Click-to-select object locking and rotation-resilient real-time target tracking.

Combines chromatic/background foreground segmentation (so clicking any face of a
multicolored polyhedron locks onto the entire object and keeps tracking as different
colored faces rotate into view) with local template matching fallback for low-contrast objects.
"""

from __future__ import annotations

import threading
from dataclasses import dataclass
from typing import Any

import cv2
import numpy as np

TRACK_WORK_WIDTH = 320


@dataclass
class TargetLockSnapshot:
    locked: bool
    bbox: tuple[float, float, float, float] | None  # normalized (x, y, w, h) in [0, 1]
    confidence: float
    status: str  # "unlocked" | "locked" | "lost"

    def to_dict(self) -> dict[str, Any]:
        return {
            "locked": self.locked,
            "bbox": [round(v, 4) for v in self.bbox] if self.bbox is not None else None,
            "confidence": round(float(self.confidence), 3),
            "status": self.status,
        }


def _clamp_bbox(x: float, y: float, w: float, h: float) -> tuple[float, float, float, float]:
    w = max(0.05, min(1.0, float(w)))
    h = max(0.05, min(1.0, float(h)))
    x = max(0.0, min(1.0 - w, float(x)))
    y = max(0.0, min(1.0 - h, float(y)))
    return (x, y, w, h)


def _resize_work(bgr_frame: np.ndarray) -> np.ndarray:
    fh, fw = bgr_frame.shape[:2]
    scale = min(1.0, TRACK_WORK_WIDTH / max(fw, 1))
    ww = max(48, int(round(fw * scale)))
    wh = max(48, int(round(fh * scale)))
    return cv2.resize(bgr_frame, (ww, wh), interpolation=cv2.INTER_AREA)


def _chromatic_object_mask(small_bgr: np.ndarray) -> np.ndarray:
    """Segments contiguous saturated/colored objects (such as a multicolored polyhedron)
    cleanly even against cluttered neutral/wood/wall room backgrounds."""
    smooth = cv2.GaussianBlur(small_bgr, (5, 5), 0)
    hsv = cv2.cvtColor(smooth, cv2.COLOR_BGR2HSV)
    lab = cv2.cvtColor(smooth, cv2.COLOR_BGR2LAB).astype(np.float32)

    sat = hsv[:, :, 1]
    val = hsv[:, :, 2]
    chroma = np.hypot(lab[:, :, 1] - 128.0, lab[:, :, 2] - 128.0)

    # Solid-colored faces have strong saturation/chroma even under webcam blur.
    mask = (((sat >= 55) & (val >= 35)) | ((chroma >= 18.0) & (val >= 35))).astype(np.uint8) * 255
    k_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (11, 11))
    k_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, k_close)
    mask = cv2.morphologyEx(mask, cv2.MORPH_OPEN, k_open)
    return mask


def _foreground_mask_from_border(small_bgr: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Segments foreground objects distinct from the outer frame border in LAB + HSV space."""
    wh, ww = small_bgr.shape[:2]
    smooth = cv2.GaussianBlur(small_bgr, (5, 5), 0)
    lab = cv2.cvtColor(smooth, cv2.COLOR_BGR2LAB).astype(np.float32)
    hsv = cv2.cvtColor(smooth, cv2.COLOR_BGR2HSV)
    sat = hsv[:, :, 1]

    bw = max(4, ww // 14)
    bh = max(4, wh // 14)
    border = np.concatenate(
        [
            lab[:bh, :, :].reshape(-1, 3),
            lab[wh - bh :, :, :].reshape(-1, 3),
            lab[:, :bw, :].reshape(-1, 3),
            lab[:, ww - bw :, :].reshape(-1, 3),
        ],
        axis=0,
    )
    bg_med = np.median(border, axis=0)
    diff = (lab - bg_med) * np.array([0.50, 1.25, 1.25], dtype=np.float32)
    dist = np.linalg.norm(diff, axis=2)

    fg = ((dist > 22.0) | ((sat >= 52) & (dist > 13.0))).astype(np.uint8) * 255
    k_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (9, 9))
    k_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
    fg = cv2.morphologyEx(fg, cv2.MORPH_CLOSE, k_close)
    fg = cv2.morphologyEx(fg, cv2.MORPH_OPEN, k_open)
    return fg, bg_med


def _detect_object_box_around_point(
    bgr_frame: np.ndarray,
    nx: float,
    ny: float,
) -> tuple[tuple[float, float, float, float], str]:
    """Finds the full foreground object (including multi-colored faces) containing (nx, ny).

    Returns (normalized_bbox, tracking_mode) where tracking_mode is one of:
    'chromatic', 'foreground', or 'template'.
    """
    small = _resize_work(bgr_frame)
    wh, ww = small.shape[:2]
    cx = int(round(max(0.0, min(1.0, nx)) * (ww - 1)))
    cy = int(round(max(0.0, min(1.0, ny)) * (wh - 1)))
    frame_area = float(ww * wh)

    # 1. Chromatic whole-object contour detection: isolates multicolored polyhedra cleanly
    #    even on cluttered room/desk backgrounds without merging into walls or tabletops.
    chroma_mask = _chromatic_object_mask(small)
    contours, _ = cv2.findContours(chroma_mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    best_chroma: tuple[int, int, int, int] | None = None
    best_chroma_area = float("inf")
    for cnt in contours:
        if cv2.pointPolygonTest(cnt, (float(cx), float(cy)), True) < -8.0:
            continue
        x, y, w, h = cv2.boundingRect(cnt)
        area = float(w * h)
        if 0.010 * frame_area <= area <= 0.68 * frame_area and area < best_chroma_area:
            best_chroma_area = area
            best_chroma = (x, y, w, h)

    if best_chroma is not None:
        x, y, w, h = best_chroma
        pad_x = int(round(w * 0.08))
        pad_y = int(round(h * 0.08))
        return (
            _clamp_bbox((x - pad_x) / ww, (y - pad_y) / wh, (w + 2 * pad_x) / ww, (h + 2 * pad_y) / wh),
            "chromatic",
        )

    # 2. Whole-object foreground contour detection against outer border background.
    fg, _ = _foreground_mask_from_border(small)
    contours, _ = cv2.findContours(fg, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    best_fg: tuple[int, int, int, int] | None = None
    best_fg_area = float("inf")

    for cnt in contours:
        if cv2.pointPolygonTest(cnt, (float(cx), float(cy)), True) < -6.0:
            continue
        x, y, w, h = cv2.boundingRect(cnt)
        area = float(w * h)
        if 0.012 * frame_area <= area <= 0.72 * frame_area and area < best_fg_area:
            best_fg_area = area
            best_fg = (x, y, w, h)

    if best_fg is not None:
        x, y, w, h = best_fg
        pad_x = int(round(w * 0.08))
        pad_y = int(round(h * 0.08))
        return (
            _clamp_bbox((x - pad_x) / ww, (y - pad_y) / wh, (w + 2 * pad_x) / ww, (h + 2 * pad_y) / wh),
            "foreground",
        )

    # 3. Fallback: local color region around clicked pixel.
    lab = cv2.cvtColor(small, cv2.COLOR_BGR2LAB).astype(np.float32)
    patch = lab[max(0, cy - 4) : min(wh, cy + 5), max(0, cx - 4) : min(ww, cx + 5)]
    ref_color = np.median(patch.reshape(-1, 3), axis=0)
    dist = np.linalg.norm(lab - ref_color, axis=2)
    color_mask = (dist < 28.0).astype(np.uint8) * 255
    kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
    color_mask = cv2.morphologyEx(color_mask, cv2.MORPH_CLOSE, kernel)
    color_mask = cv2.morphologyEx(color_mask, cv2.MORPH_OPEN, kernel)

    contours, _ = cv2.findContours(color_mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    best_rect: tuple[int, int, int, int] | None = None
    best_area = float("inf")
    for cnt in contours:
        if cv2.pointPolygonTest(cnt, (float(cx), float(cy)), False) < 0:
            continue
        x, y, w, h = cv2.boundingRect(cnt)
        area = float(w * h)
        if 0.015 * frame_area <= area <= 0.65 * frame_area and area < best_area:
            best_area = area
            best_rect = (x, y, w, h)

    if best_rect is not None:
        x, y, w, h = best_rect
        pad_x = int(round(w * 0.06))
        pad_y = int(round(h * 0.06))
        return (
            _clamp_bbox((x - pad_x) / ww, (y - pad_y) / wh, (w + 2 * pad_x) / ww, (h + 2 * pad_y) / wh),
            "template",
        )

    default_w = 0.24
    default_h = 0.32
    return (
        _clamp_bbox(nx - default_w * 0.5, ny - default_h * 0.5, default_w, default_h),
        "template",
    )


class TargetTracker:
    """Hybrid rotation-invariant chromatic/foreground + template tracker (<3 ms/frame)."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._bbox: tuple[float, float, float, float] | None = None
        self._template: np.ndarray | None = None
        self._bg_lab: np.ndarray | None = None
        self._tracking_mode: str = "template"  # "chromatic" | "foreground" | "template"
        self._confidence: float = 0.0
        self._status: str = "unlocked"

    @property
    def is_locked(self) -> bool:
        with self._lock:
            return self._bbox is not None and self._status != "unlocked"

    def snapshot(self) -> TargetLockSnapshot:
        with self._lock:
            return TargetLockSnapshot(
                locked=self._bbox is not None and self._status != "unlocked",
                bbox=self._bbox,
                confidence=self._confidence,
                status=self._status,
            )

    def current_bbox(self) -> list[float] | None:
        with self._lock:
            if self._bbox is None or self._status == "unlocked":
                return None
            return [round(v, 4) for v in self._bbox]

    def select_point(self, bgr_frame: np.ndarray, nx: float, ny: float) -> dict[str, Any]:
        bbox, mode = _detect_object_box_around_point(bgr_frame, nx, ny)
        return self.select_box(
            bgr_frame,
            bbox[0],
            bbox[1],
            bbox[2],
            bbox[3],
            tracking_mode=mode,
        )

    def select_box(
        self,
        bgr_frame: np.ndarray,
        nx: float,
        ny: float,
        nw: float,
        nh: float,
        tracking_mode: str | None = None,
    ) -> dict[str, Any]:
        bbox = _clamp_bbox(nx, ny, nw, nh)
        small = _resize_work(bgr_frame)
        gray = cv2.cvtColor(small, cv2.COLOR_BGR2GRAY)
        tpl = self._crop_normalized(gray, bbox)
        if tpl is None:
            raise RuntimeError("Selected target region is too small to track")

        chroma_mask = _chromatic_object_mask(small)
        fg_mask, bg_med = _foreground_mask_from_border(small)
        if tracking_mode is None:
            chroma_crop = self._crop_normalized(chroma_mask, bbox)
            chroma_ratio = (
                float(np.count_nonzero(chroma_crop)) / float(max(chroma_crop.size, 1))
                if chroma_crop is not None
                else 0.0
            )
            fg_crop = self._crop_normalized(fg_mask, bbox)
            fg_ratio = (
                float(np.count_nonzero(fg_crop)) / float(max(fg_crop.size, 1))
                if fg_crop is not None
                else 0.0
            )
            if chroma_ratio >= 0.16:
                mode = "chromatic"
            elif fg_ratio >= 0.18:
                mode = "foreground"
            else:
                mode = "template"
        else:
            mode = tracking_mode

        with self._lock:
            self._bbox = bbox
            self._template = tpl
            self._bg_lab = bg_med
            self._tracking_mode = mode
            self._confidence = 1.0
            self._status = "locked"
            return TargetLockSnapshot(True, self._bbox, self._confidence, self._status).to_dict()

    def clear(self) -> dict[str, Any]:
        with self._lock:
            self._bbox = None
            self._template = None
            self._bg_lab = None
            self._tracking_mode = "template"
            self._confidence = 0.0
            self._status = "unlocked"
            return TargetLockSnapshot(False, None, 0.0, "unlocked").to_dict()

    def update(self, bgr_frame: np.ndarray) -> dict[str, Any] | None:
        with self._lock:
            if self._bbox is None or self._template is None or self._status == "unlocked":
                return None
            prev_bbox = self._bbox
            tpl = self._template
            mode = self._tracking_mode
            bg_lab = self._bg_lab

        small = _resize_work(bgr_frame)
        sh, sw = small.shape[:2]

        # 1. Rotation-invariant chromatic / foreground silhouette tracking (survives 360° color changes!).
        if mode in ("chromatic", "foreground"):
            fg_res = self._track_mask(small, prev_bbox, mode=mode, ref_bg_lab=bg_lab)
            if fg_res is not None:
                new_bbox, conf = fg_res
                with self._lock:
                    if self._status == "unlocked":
                        return None
                    self._bbox = new_bbox
                    self._confidence = conf
                    self._status = "locked"
                    return TargetLockSnapshot(True, self._bbox, self._confidence, self._status).to_dict()

        # 2. Local normalized cross-correlation template tracking (fallback for non-chromatic objects).
        gray = cv2.cvtColor(small, cv2.COLOR_BGR2GRAY)
        th, tw = tpl.shape[:2]
        if tw >= sw or th >= sh or tw < 8 or th < 8:
            return None

        px = int(round(prev_bbox[0] * sw))
        py = int(round(prev_bbox[1] * sh))
        margin_x = max(tw, int(sw * 0.25))
        margin_y = max(th, int(sh * 0.25))
        x0 = max(0, px - margin_x)
        y0 = max(0, py - margin_y)
        x1 = min(sw, px + tw + margin_x)
        y1 = min(sh, py + th + margin_y)

        search = gray[y0:y1, x0:x1]
        if search.shape[0] < th or search.shape[1] < tw:
            return None

        res = cv2.matchTemplate(search, tpl, cv2.TM_CCOEFF_NORMED)
        _, max_val, _, max_loc = cv2.minMaxLoc(res)
        conf = float(max(0.0, min(1.0, max_val)))

        with self._lock:
            if self._status == "unlocked" or self._bbox is None:
                return None
            self._confidence = conf
            if conf >= 0.40:
                new_x = (x0 + max_loc[0]) / float(sw)
                new_y = (y0 + max_loc[1]) / float(sh)
                alpha = 0.55
                sx = prev_bbox[0] * (1.0 - alpha) + new_x * alpha
                sy = prev_bbox[1] * (1.0 - alpha) + new_y * alpha
                self._bbox = _clamp_bbox(sx, sy, prev_bbox[2], prev_bbox[3])
                self._status = "locked"

                if conf >= 0.60:
                    fresh = self._crop_normalized(gray, self._bbox)
                    if fresh is not None and fresh.shape == tpl.shape:
                        self._template = cv2.addWeighted(tpl, 0.85, fresh, 0.15, 0.0)
            else:
                self._status = "lost"

            return TargetLockSnapshot(True, self._bbox, self._confidence, self._status).to_dict()

    def _track_mask(
        self,
        small_bgr: np.ndarray,
        prev_bbox: tuple[float, float, float, float],
        mode: str,
        ref_bg_lab: np.ndarray | None,
    ) -> tuple[tuple[float, float, float, float], float] | None:
        wh, ww = small_bgr.shape[:2]
        if mode == "chromatic":
            fg = _chromatic_object_mask(small_bgr)
        elif ref_bg_lab is None:
            fg, _ = _foreground_mask_from_border(small_bgr)
        else:
            smooth = cv2.GaussianBlur(small_bgr, (5, 5), 0)
            lab = cv2.cvtColor(smooth, cv2.COLOR_BGR2LAB).astype(np.float32)
            hsv = cv2.cvtColor(smooth, cv2.COLOR_BGR2HSV)
            sat = hsv[:, :, 1]
            diff = (lab - ref_bg_lab) * np.array([0.50, 1.25, 1.25], dtype=np.float32)
            dist = np.linalg.norm(diff, axis=2)
            fg = ((dist > 20.0) | ((sat >= 50) & (dist > 12.0))).astype(np.uint8) * 255
            k_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (9, 9))
            k_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
            fg = cv2.morphologyEx(fg, cv2.MORPH_CLOSE, k_close)
            fg = cv2.morphologyEx(fg, cv2.MORPH_OPEN, k_open)

        # Restrict candidate search to a generous window around previous center.
        prev_cx = (prev_bbox[0] + prev_bbox[2] * 0.5) * ww
        prev_cy = (prev_bbox[1] + prev_bbox[3] * 0.5) * wh
        prev_area = max(1.0, (prev_bbox[2] * ww) * (prev_bbox[3] * wh))
        max_dist = max(ww, wh) * 0.35

        contours, _ = cv2.findContours(fg, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
        best_cand: tuple[int, int, int, int] | None = None
        best_score = 0.0

        for cnt in contours:
            x, y, w, h = cv2.boundingRect(cnt)
            box_area = float(w * h)
            if box_area < prev_area * 0.25 or box_area > prev_area * 3.5:
                continue
            cx = x + w * 0.5
            cy = y + h * 0.5
            dist_px = float(np.hypot(cx - prev_cx, cy - prev_cy))
            if dist_px > max_dist:
                continue
            dist_score = max(0.0, 1.0 - dist_px / max_dist)
            size_ratio = min(box_area, prev_area) / max(box_area, prev_area)
            score = 0.60 * dist_score + 0.40 * size_ratio
            if score > best_score:
                best_score = score
                best_cand = (x, y, w, h)

        if best_cand is None or best_score < 0.32:
            return None

        x, y, w, h = best_cand
        pad_x = int(round(w * 0.07))
        pad_y = int(round(h * 0.07))
        cand_norm = _clamp_bbox(
            (x - pad_x) / ww,
            (y - pad_y) / wh,
            (w + 2 * pad_x) / ww,
            (h + 2 * pad_y) / wh,
        )

        # Smooth bbox transition (position follows fast, size adapts gently).
        a_pos = 0.50
        a_size = 0.25
        nx = prev_bbox[0] * (1.0 - a_pos) + cand_norm[0] * a_pos
        ny = prev_bbox[1] * (1.0 - a_pos) + cand_norm[1] * a_pos
        nw = prev_bbox[2] * (1.0 - a_size) + cand_norm[2] * a_size
        nh = prev_bbox[3] * (1.0 - a_size) + cand_norm[3] * a_size
        return _clamp_bbox(nx, ny, nw, nh), float(min(0.99, 0.55 + 0.45 * best_score))

    @staticmethod
    def _crop_normalized(
        img: np.ndarray,
        bbox: tuple[float, float, float, float],
    ) -> np.ndarray | None:
        gh, gw = img.shape[:2]
        x = int(round(bbox[0] * gw))
        y = int(round(bbox[1] * gh))
        w = max(8, int(round(bbox[2] * gw)))
        h = max(8, int(round(bbox[3] * gh)))
        x = max(0, min(gw - w, x))
        y = max(0, min(gh - h, y))
        crop = img[y : y + h, x : x + w]
        if crop.size == 0 or crop.shape[0] < 8 or crop.shape[1] < 8:
            return None
        return crop.copy()
