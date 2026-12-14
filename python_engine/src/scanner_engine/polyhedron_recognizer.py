"""Blur-resilient recognition of multicolored solid-face polyhedra in CIE LAB color space."""

from __future__ import annotations

import threading
from dataclasses import asdict, dataclass, field
from typing import Any

import cv2
import numpy as np

WORK_WIDTH = 360

# Named reference colors in RGB for human-readable face labels.
_NAMED_COLORS: list[tuple[str, tuple[int, int, int]]] = [
    ("Red", (210, 45, 45)),
    ("Orange", (230, 125, 35)),
    ("Yellow", (230, 210, 45)),
    ("Lime", (130, 200, 50)),
    ("Green", (40, 165, 70)),
    ("Teal", (40, 175, 165)),
    ("Cyan", (55, 195, 225)),
    ("Blue", (45, 95, 215)),
    ("Purple", (135, 65, 195)),
    ("Magenta", (205, 55, 155)),
    ("Pink", (230, 125, 165)),
    ("White", (230, 230, 230)),
    ("Gray", (135, 135, 135)),
    ("Dark", (45, 45, 45)),
]


def classify_color_name(rgb: tuple[int, int, int]) -> str:
    r, g, b = rgb
    hsv = cv2.cvtColor(np.uint8([[[b, g, r]]]), cv2.COLOR_BGR2HSV)[0, 0]
    h, s, v = int(hsv[0]), int(hsv[1]), int(hsv[2])
    if s < 35:
        if v > 195:
            return "White"
        if v < 65:
            return "Dark"
        return "Gray"
    # Match nearest chromatic reference in LAB space for perceptual accuracy.
    sample_lab = cv2.cvtColor(np.uint8([[[b, g, r]]]), cv2.COLOR_BGR2LAB)[0, 0].astype(np.float32)
    best_name = "Color"
    best_dist = float("inf")
    for name, (rr, gg, bb) in _NAMED_COLORS:
        if name in ("White", "Gray", "Dark"):
            continue
        ref_lab = cv2.cvtColor(np.uint8([[[bb, gg, rr]]]), cv2.COLOR_BGR2LAB)[0, 0].astype(
            np.float32
        )
        d = float(np.linalg.norm((sample_lab - ref_lab) * np.array([0.4, 1.2, 1.2])))
        if d < best_dist:
            best_dist = d
            best_name = name
    return best_name


@dataclass
class DetectedFace:
    face_index: int
    color_name: str
    rgb: list[int]
    lab: list[float]
    area_ratio: float
    centroid: list[float]  # normalized [nx, ny] in full frame
    polygon: list[list[float]]  # normalized [[nx, ny], ...] in full frame
    vertex_count: int
    confidence: float


@dataclass
class PolyhedronDetection:
    detected: bool
    bbox: list[float] | None  # normalized [x, y, w, h]
    face_count: int
    faces: list[DetectedFace] = field(default_factory=list)
    adjacencies: list[list[int]] = field(default_factory=list)
    blur_score: float = 0.0

    def to_dict(self) -> dict[str, Any]:
        return {
            "detected": self.detected,
            "bbox": [round(v, 4) for v in self.bbox] if self.bbox is not None else None,
            "face_count": self.face_count,
            "faces": [asdict(f) for f in self.faces],
            "adjacencies": self.adjacencies,
            "blur_score": round(float(self.blur_score), 2),
        }


def _preprocess_for_blur(bgr: np.ndarray) -> np.ndarray:
    """Recovers face boundaries on slightly blurry webcam footage without boosting noise."""
    # Edge-preserving bilateral smooth homogenizes solid face interiors.
    smooth = cv2.bilateralFilter(bgr, d=7, sigmaColor=42, sigmaSpace=42)
    # Mild unsharp mask sharpens blurry transitions between differently colored faces.
    blurred = cv2.GaussianBlur(smooth, (0, 0), sigmaX=1.6)
    sharpened = cv2.addWeighted(smooth, 1.45, blurred, -0.45, 0)
    return sharpened


def _extract_foreground_mask(
    roi_bgr: np.ndarray,
    min_saturation: int = 42,
) -> np.ndarray:
    """Separates the multicolored polyhedron from background using border color model + saturation."""
    rh, rw = roi_bgr.shape[:2]
    lab = cv2.cvtColor(roi_bgr, cv2.COLOR_BGR2LAB).astype(np.float32)
    hsv = cv2.cvtColor(roi_bgr, cv2.COLOR_BGR2HSV)
    sat = hsv[:, :, 1]

    # Sample the outer border strip of the ROI as a background reference.
    bw = max(2, min(8, rw // 12))
    bh = max(2, min(8, rh // 12))
    border_pixels = np.concatenate(
        [
            lab[:bh, :, :].reshape(-1, 3),
            lab[rh - bh :, :, :].reshape(-1, 3),
            lab[:, :bw, :].reshape(-1, 3),
            lab[:, rw - bw :, :].reshape(-1, 3),
        ],
        axis=0,
    )
    bg_med = np.median(border_pixels, axis=0)
    # Weighted LAB distance (emphasizes chromaticity a*, b* over brightness L*).
    diff = (lab - bg_med) * np.array([0.45, 1.25, 1.25], dtype=np.float32)
    bg_dist = np.linalg.norm(diff, axis=2)

    # Foreground is either distinctly different from ROI border OR sufficiently chromatic.
    fg = ((bg_dist > 22.0) | ((sat >= min_saturation) & (bg_dist > 14.0))).astype(np.uint8) * 255

    kernel_close = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (7, 7))
    kernel_open = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
    fg = cv2.morphologyEx(fg, cv2.MORPH_CLOSE, kernel_close)
    fg = cv2.morphologyEx(fg, cv2.MORPH_OPEN, kernel_open)

    # Keep the largest coherent foreground body (or components near ROI center).
    num_labels, labels, stats, centroids = cv2.connectedComponentsWithStats(fg, connectivity=8)
    if num_labels <= 1:
        return fg

    cx, cy = rw * 0.5, rh * 0.5
    best_label = 0
    best_score = -1.0
    roi_area = float(rw * rh)
    for lbl in range(1, num_labels):
        area = float(stats[lbl, cv2.CC_STAT_AREA])
        if area < 0.02 * roi_area:
            continue
        dx = (centroids[lbl][0] - cx) / max(rw, 1)
        dy = (centroids[lbl][1] - cy) / max(rh, 1)
        center_bonus = 1.0 / (1.0 + 3.0 * (dx * dx + dy * dy))
        score = area * center_bonus
        if score > best_score:
            best_score = score
            best_label = lbl

    if best_label == 0:
        return np.zeros((rh, rw), dtype=np.uint8)

    mask = np.where(labels == best_label, np.uint8(255), np.uint8(0))
    return mask


class PolyhedronRecognizer:
    """Detects a multicolored solid-face polyhedron and segments individual colored faces."""

    def __init__(
        self,
        max_visible_faces: int = 7,
        color_merge_threshold: float = 20.0,
        min_face_area_fraction: float = 0.04,
    ) -> None:
        self.max_visible_faces = max_visible_faces
        self.color_merge_threshold = color_merge_threshold
        self.min_face_area_fraction = min_face_area_fraction

    def detect(
        self,
        bgr_frame: np.ndarray,
        roi_bbox: list[float] | None = None,
    ) -> PolyhedronDetection:
        fh, fw = bgr_frame.shape[:2]
        scale = min(1.0, WORK_WIDTH / max(fw, 1))
        ww = max(64, int(round(fw * scale)))
        wh = max(64, int(round(fh * scale)))
        small = cv2.resize(bgr_frame, (ww, wh), interpolation=cv2.INTER_AREA)

        if roi_bbox is not None and len(roi_bbox) == 4:
            nx, ny, nw, nh = roi_bbox
            pad_x = nw * 0.12
            pad_y = nh * 0.12
            rx0 = max(0, int(round((nx - pad_x) * ww)))
            ry0 = max(0, int(round((ny - pad_y) * wh)))
            rx1 = min(ww, int(round((nx + nw + pad_x) * ww)))
            ry1 = min(wh, int(round((ny + nh + pad_y) * wh)))
        else:
            rx0, ry0, rx1, ry1 = int(ww * 0.10), int(wh * 0.10), int(ww * 0.90), int(wh * 0.90)

        if (rx1 - rx0) < 24 or (ry1 - ry0) < 24:
            return PolyhedronDetection(detected=False, bbox=None, face_count=0)

        roi = small[ry0:ry1, rx0:rx1]
        gray_roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
        blur_score = float(cv2.Laplacian(gray_roi, cv2.CV_64F).var())

        clean_roi = _preprocess_for_blur(roi)
        fg_mask = _extract_foreground_mask(clean_roi)
        fg_pixels_count = int(np.count_nonzero(fg_mask))
        if fg_pixels_count < 120:
            return PolyhedronDetection(
                detected=False, bbox=None, face_count=0, blur_score=blur_score
            )

        # Cluster foreground pixels by LAB chromaticity (robust to shading & slight blur).
        lab_roi = cv2.cvtColor(clean_roi, cv2.COLOR_BGR2LAB).astype(np.float32)
        ys, xs = np.nonzero(fg_mask)
        fg_lab = lab_roi[ys, xs]

        # Weight chromaticity (a*, b*) strongly over lightness L* so shaded flat faces stay unified.
        weights = np.array([0.38, 1.30, 1.30], dtype=np.float32)
        features = fg_lab * weights

        k = min(self.max_visible_faces, max(2, fg_pixels_count // 160))
        criteria = (cv2.TERM_CRITERIA_EPS + cv2.TERM_CRITERIA_MAX_ITER, 25, 0.5)
        _, labels, _ = cv2.kmeans(
            features,
            k,
            None,
            criteria,
            attempts=3,
            flags=cv2.KMEANS_PP_CENTERS,
        )
        labels = labels.ravel()

        # Merge clusters whose median LAB colors are closer than color_merge_threshold.
        cluster_ids = sorted(set(int(c) for c in labels))
        medians: dict[int, np.ndarray] = {
            cid: np.median(fg_lab[labels == cid], axis=0) for cid in cluster_ids
        }
        parent: dict[int, int] = {cid: cid for cid in cluster_ids}

        def find(cid: int) -> int:
            while parent[cid] != cid:
                parent[cid] = parent[parent[cid]]
                cid = parent[cid]
            return cid

        for i, c1 in enumerate(cluster_ids):
            for c2 in cluster_ids[i + 1 :]:
                d = float(np.linalg.norm((medians[c1] - medians[c2]) * weights))
                if d < self.color_merge_threshold:
                    r1, r2 = find(c1), find(c2)
                    if r1 != r2:
                        parent[r2] = r1

        rh, rw = clean_roi.shape[:2]
        grouped_masks: dict[int, np.ndarray] = {}
        for cid in cluster_ids:
            root = find(cid)
            if root not in grouped_masks:
                grouped_masks[root] = np.zeros((rh, rw), dtype=np.uint8)
            sel = labels == cid
            grouped_masks[root][ys[sel], xs[sel]] = 255

        # Extract clean polygonal faces from each merged color region.
        faces: list[DetectedFace] = []
        face_masks: list[np.ndarray] = []
        kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
        min_area = max(45.0, self.min_face_area_fraction * float(fg_pixels_count))

        for _, raw_mask in grouped_masks.items():
            cleaned = cv2.morphologyEx(raw_mask, cv2.MORPH_OPEN, kernel)
            cleaned = cv2.morphologyEx(cleaned, cv2.MORPH_CLOSE, kernel)

            contours, _ = cv2.findContours(cleaned, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
            if not contours:
                continue
            largest = max(contours, key=cv2.contourArea)
            area = float(cv2.contourArea(largest))
            if area < min_area:
                continue

            peri = cv2.arcLength(largest, True)
            if peri <= 1.0:
                continue

            # Fit clean polygon vertices (blur-tolerant epsilon = 3.2% of perimeter).
            approx = cv2.approxPolyDP(largest, 0.032 * peri, True)
            if len(approx) < 3:
                approx = cv2.convexHull(largest)
            if len(approx) < 3:
                continue

            face_mask = np.zeros((rh, rw), dtype=np.uint8)
            cv2.drawContours(face_mask, [largest], -1, 255, thickness=-1)

            # Erode slightly before sampling color so blurry border bleed doesn't skew face color.
            inner_mask = cv2.erode(face_mask, np.ones((3, 3), np.uint8), iterations=1)
            sample_mask = inner_mask if np.count_nonzero(inner_mask) >= 16 else face_mask

            bgr_pixels = clean_roi[sample_mask > 0]
            lab_pixels = lab_roi[sample_mask > 0]
            med_bgr = np.median(bgr_pixels, axis=0)
            med_lab = np.median(lab_pixels, axis=0)
            rgb = [int(round(med_bgr[2])), int(round(med_bgr[1])), int(round(med_bgr[0]))]

            # Compactness & color purity yield a realistic confidence score.
            hull_area = max(float(cv2.contourArea(cv2.convexHull(largest))), 1.0)
            solidity = min(1.0, area / hull_area)
            color_std = float(np.mean(np.std(lab_pixels[:, 1:], axis=0)))
            purity = max(0.0, min(1.0, 1.0 - color_std / 35.0))
            confidence = round(0.55 * solidity + 0.45 * purity, 3)

            m = cv2.moments(largest)
            if m["m00"] > 1e-3:
                cx_roi = m["m10"] / m["m00"]
                cy_roi = m["m01"] / m["m00"]
            else:
                bx, by, bw_c, bh_c = cv2.boundingRect(largest)
                cx_roi = bx + bw_c * 0.5
                cy_roi = by + bh_c * 0.5

            norm_poly = [
                [round((rx0 + float(pt[0][0])) / ww, 4), round((ry0 + float(pt[0][1])) / wh, 4)]
                for pt in approx
            ]

            faces.append(
                DetectedFace(
                    face_index=len(faces),
                    color_name=classify_color_name((rgb[0], rgb[1], rgb[2])),
                    rgb=rgb,
                    lab=[round(float(v), 2) for v in med_lab],
                    area_ratio=round(area / float(fg_pixels_count), 4),
                    centroid=[round((rx0 + cx_roi) / ww, 4), round((ry0 + cy_roi) / wh, 4)],
                    polygon=norm_poly,
                    vertex_count=len(norm_poly),
                    confidence=confidence,
                )
            )
            face_masks.append(face_mask)

        if not faces:
            return PolyhedronDetection(
                detected=False, bbox=None, face_count=0, blur_score=blur_score
            )

        # Sort faces by descending area for deterministic indexing.
        order = sorted(range(len(faces)), key=lambda i: faces[i].area_ratio, reverse=True)
        faces = [faces[i] for i in order]
        face_masks = [face_masks[i] for i in order]
        for new_idx, f in enumerate(faces):
            f.face_index = new_idx

        # Compute face adjacency (which faces touch each other along shared polyhedron edges).
        dilate_kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (9, 9))
        dilated = [cv2.dilate(m, dilate_kernel) for m in face_masks]
        adjacencies: list[list[int]] = []
        for i in range(len(faces)):
            for j in range(i + 1, len(faces)):
                overlap = int(np.count_nonzero(cv2.bitwise_and(dilated[i], dilated[j])))
                if overlap >= 12:
                    adjacencies.append([i, j])

        # Overall tight bounding box of the recognized polyhedron.
        all_xs = [pt[0] for f in faces for pt in f.polygon]
        all_ys = [pt[1] for f in faces for pt in f.polygon]
        x0, x1 = min(all_xs), max(all_xs)
        y0, y1 = min(all_ys), max(all_ys)
        poly_bbox = [x0, y0, max(0.02, x1 - x0), max(0.02, y1 - y0)]

        return PolyhedronDetection(
            detected=True,
            bbox=poly_bbox,
            face_count=len(faces),
            faces=faces,
            adjacencies=adjacencies,
            blur_score=blur_score,
        )


@dataclass
class SeenLateralFace:
    global_id: int
    color_name: str
    rgb: list[int]
    lab: list[float]
    observations: int = 1
    captured_views: int = 0
    best_area_ratio: float = 0.0
    currently_visible: bool = False


class HorizontalRotationTracker:
    """Tracks a 360-degree horizontal rotation cycle around the vertical axis.

    Matches lateral colored faces sequentially across frames, estimates horizontal angular
    progress (0..360 deg), detects full loop closure when the initial anchor face returns
    after visiting the other lateral faces, and advises optimal auto-capture timing.
    """

    def __init__(
        self,
        expected_lateral_faces: int = 4,
        lab_match_threshold: float = 24.0,
        min_step_angle_deg: float = 18.0,
    ) -> None:
        self._lock = threading.Lock()
        self.expected_lateral_faces = max(3, min(12, int(expected_lateral_faces)))
        self.lab_match_threshold = float(lab_match_threshold)
        self.min_step_angle_deg = float(min_step_angle_deg)
        self.reset()

    def set_expected_lateral_faces(self, count: int) -> None:
        with self._lock:
            self.expected_lateral_faces = max(3, min(12, int(count)))
            self._reset_unlocked()

    def reset(self) -> None:
        with self._lock:
            self._reset_unlocked()

    def _reset_unlocked(self) -> None:
        self._faces: list[SeenLateralFace] = []
        self._face_labs: list[list[np.ndarray]] = []
        self._face_rgbs: list[list[np.ndarray]] = []
        self._anchor_face_id: int | None = None
        self._left_anchor: bool = False
        self._cycle_completed: bool = False
        self._dominant_face_id: int | None = None
        self._estimated_angle_deg: float = 0.0
        self._last_capture_angle_deg: float | None = None
        self._last_capture_face_signature: tuple[int, ...] = ()
        self._transition_order: list[int] = []

    def mark_captured(self, visible_global_ids: list[int]) -> None:
        with self._lock:
            self._last_capture_angle_deg = self._estimated_angle_deg
            self._last_capture_face_signature = tuple(sorted(visible_global_ids))
            for gid in visible_global_ids:
                if 0 <= gid < len(self._faces):
                    self._faces[gid].captured_views += 1

    def update(self, detection: PolyhedronDetection) -> dict[str, Any]:
        with self._lock:
            return self._update_unlocked(detection)

    def _update_unlocked(self, detection: PolyhedronDetection) -> dict[str, Any]:
        weights = np.array([0.35, 1.30, 1.30], dtype=np.float32)
        for f in self._faces:
            f.currently_visible = False

        if not detection.detected or not detection.faces:
            return self._build_state(visible_ids=[], should_auto_capture=False)

        # Match detected lateral faces to global seen lateral faces.
        used_gids: set[int] = set()
        visible_pairs: list[tuple[int, DetectedFace]] = []

        for face in detection.faces:
            # Ignore very tiny slivers when registering brand-new faces to avoid blur noise.
            lab = np.array(face.lab, dtype=np.float32)
            rgb = np.array(face.rgb, dtype=np.float32)
            best_gid = -1
            best_dist = float("inf")
            for gid, labs in enumerate(self._face_labs):
                if gid in used_gids:
                    continue
                center = np.mean(labs, axis=0)
                d = float(np.linalg.norm((lab - center) * weights))
                if d < best_dist:
                    best_dist = d
                    best_gid = gid

            if best_gid >= 0 and best_dist <= self.lab_match_threshold:
                gid = best_gid
                self._face_labs[gid].append(lab)
                self._face_rgbs[gid].append(rgb)
                if len(self._face_labs[gid]) > 40:
                    self._face_labs[gid].pop(0)
                    self._face_rgbs[gid].pop(0)
                sf = self._faces[gid]
                sf.observations += 1
                sf.best_area_ratio = max(sf.best_area_ratio, float(face.area_ratio))
                med_rgb = np.median(np.asarray(self._face_rgbs[gid]), axis=0)
                sf.rgb = [int(round(med_rgb[0])), int(round(med_rgb[1])), int(round(med_rgb[2]))]
                sf.color_name = classify_color_name((sf.rgb[0], sf.rgb[1], sf.rgb[2]))
                sf.currently_visible = True
            elif face.area_ratio >= 0.10 and face.confidence >= 0.35:
                gid = len(self._faces)
                self._face_labs.append([lab])
                self._face_rgbs.append([rgb])
                self._faces.append(
                    SeenLateralFace(
                        global_id=gid,
                        color_name=face.color_name,
                        rgb=list(face.rgb),
                        lab=list(face.lab),
                        observations=1,
                        captured_views=0,
                        best_area_ratio=float(face.area_ratio),
                        currently_visible=True,
                    )
                )
            else:
                continue

            used_gids.add(gid)
            visible_pairs.append((gid, face))

        if not visible_pairs:
            return self._build_state(visible_ids=[], should_auto_capture=False)

        # Dominant face is the largest currently visible lateral face.
        dom_gid, dom_face = max(visible_pairs, key=lambda pair: pair[1].area_ratio)
        self._dominant_face_id = dom_gid

        if self._anchor_face_id is None:
            self._anchor_face_id = dom_gid
            self._transition_order.append(dom_gid)
        else:
            if not self._transition_order or self._transition_order[-1] != dom_gid:
                self._transition_order.append(dom_gid)
            if dom_gid != self._anchor_face_id and len(self._faces) >= 2:
                self._left_anchor = True

        # Estimate horizontal rotation progress (0..360 deg) around the vertical axis.
        n_expected = max(self.expected_lateral_faces, len(self._faces))
        step_deg = 360.0 / float(n_expected)
        seen_count = len(self._faces)

        # Loop closure: after leaving the anchor face and observing all expected lateral faces
        # (minimum 3), returning cleanly to the anchor face completes the 360° horizontal cycle.
        min_distinct_for_cycle = max(3, self.expected_lateral_faces)
        if (
            self._left_anchor
            and seen_count >= min_distinct_for_cycle
            and dom_gid == self._anchor_face_id
            and dom_face.area_ratio >= 0.35
        ):
            self._cycle_completed = True
            self._estimated_angle_deg = 360.0
        elif not self._cycle_completed:
            # Smooth continuous angle estimate using dominant face index + secondary visible face ratio.
            base_angle = float(dom_gid) * step_deg
            # If a newer face (higher global_id) is entering alongside the dominant face, interpolate forward.
            sub_offset = 0.0
            for gid, face in visible_pairs:
                if gid == dom_gid:
                    continue
                is_next = (gid == dom_gid + 1) or (
                    dom_gid == n_expected - 1 and gid == self._anchor_face_id and self._left_anchor
                )
                if is_next:
                    ratio = face.area_ratio / max(dom_face.area_ratio + face.area_ratio, 1e-4)
                    sub_offset = max(sub_offset, ratio * step_deg * 0.85)
            candidate_angle = min(355.0, base_angle + sub_offset)
            # Keep angle monotonic forward during a scan cycle.
            if candidate_angle > self._estimated_angle_deg:
                self._estimated_angle_deg = candidate_angle

        visible_ids = [gid for gid, _ in visible_pairs]
        should_capture = self._should_trigger_capture(visible_ids)
        return self._build_state(visible_ids=visible_ids, should_auto_capture=should_capture)

    def _should_trigger_capture(self, visible_ids: list[int]) -> bool:
        if not visible_ids or self._cycle_completed:
            return False
        if self._last_capture_angle_deg is None:
            return True
        delta_deg = abs(self._estimated_angle_deg - self._last_capture_angle_deg)
        if delta_deg >= self.min_step_angle_deg:
            return True
        # Also trigger when a brand-new uncaptured lateral face enters clear view.
        if any(self._faces[gid].captured_views == 0 for gid in visible_ids):
            return True
        return False

    def _build_state(self, visible_ids: list[int], should_auto_capture: bool) -> dict[str, Any]:
        seen_count = len(self._faces)
        n_expected = max(self.expected_lateral_faces, seen_count)
        progress = 1.0 if self._cycle_completed else min(0.99, self._estimated_angle_deg / 360.0)

        if self._cycle_completed:
            hint = f"360° cycle complete! All {seen_count} lateral faces scanned — click Finish & Save Dataset."
        elif seen_count == 0:
            hint = "Point camera at a lateral face and click the object to lock target."
        elif seen_count < n_expected:
            dom_name = (
                self._faces[self._dominant_face_id].color_name
                if self._dominant_face_id is not None and self._dominant_face_id < seen_count
                else "Object"
            )
            hint = (
                f"Viewing {dom_name} ({seen_count}/{n_expected} lateral faces seen, "
                f"~{self._estimated_angle_deg:.0f}°) — rotate horizontally around vertical axis."
            )
        else:
            anchor_name = (
                self._faces[self._anchor_face_id].color_name
                if self._anchor_face_id is not None and self._anchor_face_id < seen_count
                else "Face 1"
            )
            hint = (
                f"All {seen_count} lateral faces detected (~{self._estimated_angle_deg:.0f}°) — "
                f"continue rotating until {anchor_name} returns to close 360°."
            )

        return {
            "expected_lateral_faces": self.expected_lateral_faces,
            "seen_face_count": seen_count,
            "visible_global_ids": visible_ids,
            "estimated_angle_deg": round(self._estimated_angle_deg, 1),
            "cycle_progress": round(progress, 3),
            "cycle_completed": self._cycle_completed,
            "should_auto_capture": should_auto_capture,
            "rotation_hint": hint,
            "seen_faces": [asdict(f) for f in self._faces],
        }

