"""Multi-view scan session management, quality assessment, and dataset persistence."""

from __future__ import annotations

import datetime
import json
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

import cv2
import numpy as np

from scanner_engine.camera_manager import select_sharpest_frame
from scanner_engine.object_segmenter import ObjectSegmenter, save_mask_png, validate_mask


@dataclass
class FrameQuality:
    blur_score: float
    is_blurry: bool
    mean_brightness: float
    exposure_status: str
    is_duplicate: bool
    quality_grade: str
    warnings: list[str] = field(default_factory=list)


@dataclass
class CapturedFrameRecord:
    frame_id: str
    filename: str
    image_path: str
    thumbnail_path: str
    width: int
    height: int
    blur_score: float
    is_blurry: bool
    mean_brightness: float
    exposure_status: str
    is_duplicate: bool
    quality_grade: str
    warnings: list[str]
    captured_utc: str
    target_bbox: list[float] | None = None
    polyhedron_faces: list[dict[str, Any]] | None = None
    capture_index: int | None = None
    commanded_angle_deg: float | None = None
    actual_angle_deg: float | None = None
    mask_path: str | None = None
    segmentation_status: str | None = None
    segmentation_method: str | None = None
    burst_frame_count: int | None = None


def generate_angle_sequence(
    rotation_range: float = 360.0,
    angle_step: float = 10.0,
) -> list[float]:
    """Generates the ordered yaw angle sequence (default: 0°, 10°, ..., 350° = 36 positions)."""
    rot = max(10.0, min(360.0, float(rotation_range)))
    step = max(1.0, min(180.0, float(angle_step)))
    count = max(1, int(round(rot / step)))
    angles: list[float] = []
    for idx in range(count):
        ang = round(idx * step, 3)
        if ang >= rot - 1e-6:
            break
        angles.append(ang)
    return angles


def format_angle_stem(angle_deg: float) -> str:
    """Formats an angle (e.g. 0.0 -> '000', 10.0 -> '010', 12.5 -> '012_5')."""
    rounded = round(float(angle_deg), 2)
    if abs(rounded - round(rounded)) < 1e-3:
        return f"{int(round(rounded)) % 360:03d}"
    whole = int(rounded) % 360
    frac = int(round((rounded - int(rounded)) * 10))
    return f"{whole:03d}_{frac}"


def assess_image_quality(
    bgr_frame: np.ndarray,
    prev_gray_small: np.ndarray | None = None,
    blur_threshold: float = 80.0,
    duplicate_mad_threshold: float = 6.0,
) -> tuple[FrameQuality, np.ndarray]:
    """Evaluates sharpness (Laplacian variance), exposure, and similarity to previous frame."""
    gray = cv2.cvtColor(bgr_frame, cv2.COLOR_BGR2GRAY)
    blur_score = float(cv2.Laplacian(gray, cv2.CV_64F).var())
    is_blurry = blur_score < blur_threshold

    mean_brightness = float(np.mean(gray))
    if mean_brightness < 45.0:
        exposure_status = "underexposed"
    elif mean_brightness > 215.0:
        exposure_status = "overexposed"
    else:
        exposure_status = "good"

    small = cv2.resize(gray, (64, 64), interpolation=cv2.INTER_AREA).astype(np.float32)
    is_duplicate = False
    if prev_gray_small is not None and prev_gray_small.shape == small.shape:
        mad = float(np.mean(np.abs(small - prev_gray_small)))
        if mad < duplicate_mad_threshold:
            is_duplicate = True

    warnings: list[str] = []
    if is_blurry:
        warnings.append(f"Image may be blurry (sharpness {blur_score:.1f} < {blur_threshold:.0f})")
    if exposure_status == "underexposed":
        warnings.append(f"Image appears underexposed (brightness {mean_brightness:.0f}/255)")
    elif exposure_status == "overexposed":
        warnings.append(f"Image appears overexposed (brightness {mean_brightness:.0f}/255)")
    if is_duplicate:
        warnings.append("Very similar to previous frame — rotate object further")

    if is_blurry or exposure_status != "good":
        grade = "poor"
    elif is_duplicate:
        grade = "warning"
    else:
        grade = "good"

    return (
        FrameQuality(
            blur_score=round(blur_score, 2),
            is_blurry=is_blurry,
            mean_brightness=round(mean_brightness, 1),
            exposure_status=exposure_status,
            is_duplicate=is_duplicate,
            quality_grade=grade,
            warnings=warnings,
        ),
        small,
    )


def _save_ppm_thumbnail(bgr_frame: np.ndarray, dest: Path, max_w: int = 180) -> None:
    """Saves a fast binary P6 PPM thumbnail so the Rust UI loads thumbnails with zero decode deps."""
    h, w = bgr_frame.shape[:2]
    scale = min(1.0, max_w / max(w, 1))
    tw = max(1, int(round(w * scale)))
    th = max(1, int(round(h * scale)))
    resized = cv2.resize(bgr_frame, (tw, th), interpolation=cv2.INTER_AREA)
    rgb = cv2.cvtColor(resized, cv2.COLOR_BGR2RGB)
    header = f"P6\n{tw} {th}\n255\n".encode("ascii")
    dest.write_bytes(header + rgb.tobytes())


class ScanSessionManager:
    """Coordinates active multi-view scan sessions and preserves original images on disk."""

    def __init__(self) -> None:
        self._scan_id: str | None = None
        self._session_dir: Path | None = None
        self._images_dir: Path | None = None
        self._masks_dir: Path | None = None
        self._metadata_dir: Path | None = None
        self._thumbs_dir: Path | None = None
        self._mode: str = "manual_photogrammetry"
        self._camera_info: dict[str, Any] = {}
        self._scan_config: dict[str, Any] = {}
        self._status: str = "idle"
        self._created_utc: str = ""
        self._frame_seq: int = 0
        self._frames: list[CapturedFrameRecord] = []
        self._prev_gray_small: np.ndarray | None = None
        self._blur_threshold: float = 80.0
        self.segmenter = ObjectSegmenter()

    @property
    def is_active(self) -> bool:
        return self._status == "active" and self._session_dir is not None

    def start_session(
        self,
        session_dir: str | Path,
        scan_id: str,
        mode: str,
        camera_info: dict[str, Any] | None = None,
        blur_threshold: float = 80.0,
        scan_config: dict[str, Any] | None = None,
        overwrite: bool = False,
    ) -> dict[str, Any]:
        root = Path(session_dir)
        images_dir = root / "images"
        masks_dir = root / "masks"
        metadata_dir = root / "metadata"
        thumbs_dir = root / "thumbnails"

        if not overwrite and images_dir.exists() and any(images_dir.iterdir()):
            raise RuntimeError(
                f"Scan dataset '{root}' already contains captured images. "
                "Create a new scan ID or confirm overwrite explicitly."
            )

        try:
            images_dir.mkdir(parents=True, exist_ok=True)
            masks_dir.mkdir(parents=True, exist_ok=True)
            metadata_dir.mkdir(parents=True, exist_ok=True)
            thumbs_dir.mkdir(parents=True, exist_ok=True)
            probe = images_dir / ".write_check"
            probe.write_text("ok", encoding="utf-8")
            probe.unlink(missing_ok=True)
        except OSError as exc:
            raise RuntimeError(f"Capture directory '{root}' is not writable: {exc}") from exc

        self._scan_id = scan_id
        self._session_dir = root
        self._images_dir = images_dir
        self._masks_dir = masks_dir
        self._metadata_dir = metadata_dir
        self._thumbs_dir = thumbs_dir
        self._mode = mode
        self._camera_info = dict(camera_info or {})
        self._scan_config = dict(scan_config or {})
        if mode == "automated_turntable":
            rot = float(self._scan_config.get("rotation_range", 360.0))
            step = float(self._scan_config.get("angle_step", 10.0))
            self._scan_config.setdefault("rotation_range", rot)
            self._scan_config.setdefault("angle_step", step)
            self._scan_config.setdefault("capture_frames", 5)
            self._scan_config.setdefault("settle_time_ms", 500)
            self._scan_config.setdefault("auto_segmentation", True)
            self._scan_config.setdefault("reconstruction_method", "visual_hull")
            self._scan_config["expected_angles"] = generate_angle_sequence(rot, step)
        self._status = "active"
        self._created_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
        self._frame_seq = 0
        self._frames = []
        self._prev_gray_small = None
        self._blur_threshold = float(blur_threshold)

        self._write_metadata()

        return {
            "scan_id": scan_id,
            "session_dir": str(root),
            "images_dir": str(images_dir),
            "masks_dir": str(masks_dir),
            "metadata_dir": str(metadata_dir),
            "mode": mode,
            "status": self._status,
            "expected_angles": self._scan_config.get("expected_angles", []),
        }

    def capture_frame(
        self,
        bgr_frame: np.ndarray,
        blur_threshold: float | None = None,
        target_bbox: list[float] | None = None,
        polyhedron_detection: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        if not self.is_active or self._images_dir is None or self._thumbs_dir is None:
            raise RuntimeError("No active scan session. Click START SCAN first.")

        threshold = float(blur_threshold) if blur_threshold is not None else self._blur_threshold
        self._frame_seq += 1
        frame_id = f"frame_{self._frame_seq:04d}"
        filename = f"{frame_id}.jpg"
        image_path = self._images_dir / filename
        thumb_path = self._thumbs_dir / f"{frame_id}.ppm"

        ok = cv2.imwrite(str(image_path), bgr_frame, [int(cv2.IMWRITE_JPEG_QUALITY), 95])
        if not ok or not image_path.exists():
            raise RuntimeError(f"Failed to write captured image '{image_path}'")

        _save_ppm_thumbnail(bgr_frame, thumb_path)

        # If a target object is locked, assess sharpness & exposure on the target ROI itself.
        eval_region = bgr_frame
        if target_bbox and len(target_bbox) == 4:
            fh, fw = bgr_frame.shape[:2]
            rx = max(0, int(round(target_bbox[0] * fw)))
            ry = max(0, int(round(target_bbox[1] * fh)))
            rw = max(16, int(round(target_bbox[2] * fw)))
            rh = max(16, int(round(target_bbox[3] * fh)))
            crop = bgr_frame[ry : min(fh, ry + rh), rx : min(fw, rx + rw)]
            if crop.size > 0 and crop.shape[0] >= 16 and crop.shape[1] >= 16:
                eval_region = crop

        quality, small = assess_image_quality(
            eval_region,
            prev_gray_small=self._prev_gray_small,
            blur_threshold=threshold,
        )
        self._prev_gray_small = small

        h, w = bgr_frame.shape[:2]
        record = CapturedFrameRecord(
            frame_id=frame_id,
            filename=filename,
            image_path=str(image_path),
            thumbnail_path=str(thumb_path),
            width=int(w),
            height=int(h),
            blur_score=quality.blur_score,
            is_blurry=quality.is_blurry,
            mean_brightness=quality.mean_brightness,
            exposure_status=quality.exposure_status,
            is_duplicate=quality.is_duplicate,
            quality_grade=quality.quality_grade,
            warnings=quality.warnings,
            captured_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
            target_bbox=list(target_bbox) if target_bbox else None,
            polyhedron_faces=(
                list(polyhedron_detection.get("faces", []))
                if polyhedron_detection and polyhedron_detection.get("detected")
                else None
            ),
        )
        self._frames.append(record)
        self._write_metadata()

        payload = asdict(record)
        payload["capture_count"] = len(self._frames)
        return payload

    def capture_angle_burst(
        self,
        bgr_frames: list[np.ndarray],
        commanded_angle_deg: float,
        capture_index: int,
        actual_angle_deg: float | None = None,
        blur_threshold: float | None = None,
        target_bbox: list[float] | None = None,
        auto_segment: bool = True,
    ) -> dict[str, Any]:
        """Selects the sharpest frame from a burst, segments its silhouette, and saves angle files."""
        if (
            not self.is_active
            or self._images_dir is None
            or self._masks_dir is None
            or self._thumbs_dir is None
        ):
            raise RuntimeError("No active scan session. Click START SCAN first.")
        if not bgr_frames:
            raise RuntimeError("No frames available in capture burst.")

        best_frame, _, burst_scores = select_sharpest_frame(bgr_frames, roi_bbox=target_bbox)
        threshold = float(blur_threshold) if blur_threshold is not None else self._blur_threshold

        stem = format_angle_stem(commanded_angle_deg)
        frame_id = f"angle_{stem}"
        filename = f"{stem}.png"
        image_path = self._images_dir / filename
        thumb_path = self._thumbs_dir / f"{frame_id}.ppm"

        ok = cv2.imwrite(str(image_path), best_frame)
        if not ok or not image_path.exists():
            raise RuntimeError(f"Failed to write captured image '{image_path}'")

        _save_ppm_thumbnail(best_frame, thumb_path)

        eval_region = best_frame
        if target_bbox and len(target_bbox) == 4:
            fh, fw = best_frame.shape[:2]
            rx = max(0, int(round(target_bbox[0] * fw)))
            ry = max(0, int(round(target_bbox[1] * fh)))
            rw = max(16, int(round(target_bbox[2] * fw)))
            rh = max(16, int(round(target_bbox[3] * fh)))
            crop = best_frame[ry : min(fh, ry + rh), rx : min(fw, rx + rw)]
            if crop.size > 0 and crop.shape[0] >= 16 and crop.shape[1] >= 16:
                eval_region = crop

        quality, small = assess_image_quality(
            eval_region,
            prev_gray_small=self._prev_gray_small,
            blur_threshold=threshold,
            duplicate_mad_threshold=2.0,  # 10-degree turns naturally have small pixel deltas
        )
        self._prev_gray_small = small

        mask_path_str: str | None = None
        seg_status = "skipped"
        seg_method: str | None = None
        warnings = list(quality.warnings)
        seg_bbox = list(target_bbox) if target_bbox else None

        if auto_segment:
            seg = self.segmenter.segment(best_frame, roi_bbox=target_bbox)
            mask_dest = self._masks_dir / filename
            save_mask_png(seg.mask, mask_dest)
            mask_path_str = str(mask_dest)
            seg_status = "valid" if seg.valid else "invalid"
            seg_method = seg.method
            if seg.bbox_norm is not None and seg_bbox is None:
                seg_bbox = seg.bbox_norm
            warnings.extend(seg.warnings)

        grade = quality.quality_grade
        if seg_status == "invalid":
            grade = "poor"

        h, w = best_frame.shape[:2]
        record = CapturedFrameRecord(
            frame_id=frame_id,
            filename=filename,
            image_path=str(image_path),
            thumbnail_path=str(thumb_path),
            width=int(w),
            height=int(h),
            blur_score=quality.blur_score,
            is_blurry=quality.is_blurry,
            mean_brightness=quality.mean_brightness,
            exposure_status=quality.exposure_status,
            is_duplicate=quality.is_duplicate,
            quality_grade=grade,
            warnings=warnings,
            captured_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
            target_bbox=seg_bbox,
            capture_index=int(capture_index),
            commanded_angle_deg=round(float(commanded_angle_deg), 3),
            actual_angle_deg=(
                round(float(actual_angle_deg), 3) if actual_angle_deg is not None else None
            ),
            mask_path=mask_path_str,
            segmentation_status=seg_status,
            segmentation_method=seg_method,
            burst_frame_count=len(bgr_frames),
        )

        # Replace existing record for the same angle if retaking a position.
        existing_idx = next(
            (i for i, f in enumerate(self._frames) if f.frame_id == frame_id), None
        )
        if existing_idx is not None:
            self._frames[existing_idx] = record
        else:
            self._frames.append(record)
        self._frames.sort(
            key=lambda f: (
                f.commanded_angle_deg if f.commanded_angle_deg is not None else 9999.0,
                f.frame_id,
            )
        )
        self._write_metadata()

        payload = asdict(record)
        payload["capture_count"] = len(self._frames)
        payload["burst_scores"] = burst_scores
        return payload

    def delete_frame(self, frame_id: str) -> dict[str, Any]:
        if not self._frames:
            raise RuntimeError("No captured frames to delete")

        idx = next((i for i, f in enumerate(self._frames) if f.frame_id == frame_id), None)
        if idx is None:
            raise RuntimeError(f"Frame '{frame_id}' not found in active session")

        removed = self._frames.pop(idx)
        for raw_path in (removed.image_path, removed.thumbnail_path, removed.mask_path):
            if not raw_path:
                continue
            try:
                Path(raw_path).unlink(missing_ok=True)
            except OSError:
                pass

        self._write_metadata()
        return {
            "frame_id": frame_id,
            "capture_count": len(self._frames),
        }

    def finish_session(self) -> dict[str, Any]:
        if not self.is_active or self._session_dir is None or self._scan_id is None:
            raise RuntimeError("No active scan session to finish")

        self._status = "completed"
        self._write_metadata()

        total = len(self._frames)
        good = sum(1 for f in self._frames if f.quality_grade == "good")
        result = {
            "scan_id": self._scan_id,
            "session_dir": str(self._session_dir),
            "frame_count": total,
            "good_frame_count": good,
            "ready_for_reconstruction": total >= 8,
        }
        return result

    def cancel_session(self) -> dict[str, Any]:
        if self._session_dir is not None and self._status == "active":
            # Preserve any captured images on disk rather than deleting user data silently.
            self._status = "cancelled"
            self._write_metadata()
        scan_id = self._scan_id
        self._status = "idle"
        self._prev_gray_small = None
        return {"scan_id": scan_id, "status": "cancelled"}

    def _write_metadata(self) -> None:
        if self._session_dir is None:
            return
        meta = {
            "scan_id": self._scan_id,
            "mode": self._mode,
            "status": self._status,
            "created_utc": self._created_utc,
            "camera": self._camera_info,
            "scan_config": self._scan_config,
            "image_count": len(self._frames),
            "images": [asdict(f) for f in self._frames],
        }
        meta_path = self._session_dir / "metadata.json"
        meta_path.write_text(json.dumps(meta, indent=2), encoding="utf-8")

        if self._metadata_dir is not None:
            self._metadata_dir.mkdir(parents=True, exist_ok=True)
            if self._scan_config:
                (self._metadata_dir / "scan_config.json").write_text(
                    json.dumps(self._scan_config, indent=2), encoding="utf-8"
                )
            capture_meta = {
                "scan_id": self._scan_id,
                "mode": self._mode,
                "completion_status": self._status,
                "created_utc": self._created_utc,
                "camera_calibration_ref": "metadata/camera_calibration.json",
                "expected_count": len(self._scan_config.get("expected_angles", [])),
                "captured_count": len(self._frames),
                "captures": [asdict(f) for f in self._frames],
            }
            (self._metadata_dir / "capture_metadata.json").write_text(
                json.dumps(capture_meta, indent=2), encoding="utf-8"
            )


def validate_turntable_dataset(
    scan_dir: str | Path,
    blur_threshold: float = 40.0,
) -> dict[str, Any]:
    """Validates captured images, masks, angles, and sharpness before 3D reconstruction."""
    root = Path(scan_dir)
    images_dir = root / "images"
    masks_dir = root / "masks"
    if not images_dir.is_dir():
        raise RuntimeError(f"Scan images directory not found: '{images_dir}'")

    scan_config_path = root / "metadata" / "scan_config.json"
    capture_meta_path = root / "metadata" / "capture_metadata.json"
    legacy_meta_path = root / "metadata.json"

    expected_angles: list[float] = []
    if scan_config_path.is_file():
        try:
            cfg = json.loads(scan_config_path.read_text(encoding="utf-8"))
            if isinstance(cfg.get("expected_angles"), list):
                expected_angles = [float(a) for a in cfg["expected_angles"]]
            elif "rotation_range" in cfg and "angle_step" in cfg:
                expected_angles = generate_angle_sequence(
                    float(cfg["rotation_range"]), float(cfg["angle_step"])
                )
        except Exception:
            pass

    captures: list[dict[str, Any]] = []
    if capture_meta_path.is_file():
        try:
            captures = json.loads(capture_meta_path.read_text(encoding="utf-8")).get("captures", [])
        except Exception:
            captures = []
    elif legacy_meta_path.is_file():
        try:
            captures = json.loads(legacy_meta_path.read_text(encoding="utf-8")).get("images", [])
        except Exception:
            captures = []

    warnings: list[str] = []
    missing_angles: list[float] = []
    blurry_angles: list[float] = []
    invalid_mask_angles: list[float] = []
    unreadable_files: list[str] = []
    valid_views: list[dict[str, Any]] = []

    by_stem: dict[str, dict[str, Any]] = {}
    for rec in captures:
        fname = rec.get("filename")
        if isinstance(fname, str):
            by_stem[Path(fname).stem] = rec

    if expected_angles:
        for angle in expected_angles:
            stem = format_angle_stem(angle)
            img_path = images_dir / f"{stem}.png"
            if not img_path.is_file():
                alt_jpg = images_dir / f"{stem}.jpg"
                img_path = alt_jpg if alt_jpg.is_file() else img_path
            if not img_path.is_file():
                missing_angles.append(angle)
                continue

            img = cv2.imread(str(img_path))
            if img is None or img.size == 0:
                unreadable_files.append(img_path.name)
                missing_angles.append(angle)
                continue

            gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
            sharpness = float(cv2.Laplacian(gray, cv2.CV_64F).var())
            if sharpness < blur_threshold:
                blurry_angles.append(angle)

            mask_path = masks_dir / f"{stem}.png"
            mask_ok = False
            if mask_path.is_file():
                m = cv2.imread(str(mask_path), cv2.IMREAD_GRAYSCALE)
                if m is not None and m.shape[:2] == img.shape[:2]:
                    mres = validate_mask(m, method="saved_mask")
                    mask_ok = mres.valid
            if not mask_ok:
                invalid_mask_angles.append(angle)

            valid_views.append(
                {
                    "angle_deg": angle,
                    "image_path": str(img_path),
                    "mask_path": str(mask_path) if mask_ok else None,
                    "sharpness": round(sharpness, 2),
                    "mask_valid": mask_ok,
                    "metadata": by_stem.get(stem),
                }
            )
    else:
        # Generic scan directory without explicit angle config
        img_files = sorted(
            p
            for p in images_dir.iterdir()
            if p.is_file() and p.suffix.lower() in {".png", ".jpg", ".jpeg", ".bmp"}
        )
        step = 360.0 / max(len(img_files), 1)
        for idx, img_path in enumerate(img_files):
            img = cv2.imread(str(img_path))
            if img is None or img.size == 0:
                unreadable_files.append(img_path.name)
                continue
            rec = by_stem.get(img_path.stem) or {}
            angle = float(rec.get("commanded_angle_deg", round(idx * step, 2)))
            gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
            sharpness = float(cv2.Laplacian(gray, cv2.CV_64F).var())
            if sharpness < blur_threshold:
                blurry_angles.append(angle)
            mask_path = masks_dir / f"{img_path.stem}.png"
            mask_ok = False
            if mask_path.is_file():
                m = cv2.imread(str(mask_path), cv2.IMREAD_GRAYSCALE)
                if m is not None and m.shape[:2] == img.shape[:2]:
                    mask_ok = validate_mask(m, method="saved_mask").valid
            if not mask_ok:
                invalid_mask_angles.append(angle)
            valid_views.append(
                {
                    "angle_deg": angle,
                    "image_path": str(img_path),
                    "mask_path": str(mask_path) if mask_ok else None,
                    "sharpness": round(sharpness, 2),
                    "mask_valid": mask_ok,
                    "metadata": rec or None,
                }
            )

    expected_count = len(expected_angles) if expected_angles else len(valid_views)
    valid_mask_count = sum(1 for v in valid_views if v["mask_valid"])

    if missing_angles:
        warnings.append(
            f"Missing {len(missing_angles)} capture position(s): "
            + ", ".join(f"{a:.0f}°" for a in missing_angles[:8])
            + ("..." if len(missing_angles) > 8 else "")
        )
    if blurry_angles:
        warnings.append(f"{len(blurry_angles)} image(s) have low sharpness (< {blur_threshold:.0f}).")
    if invalid_mask_angles:
        warnings.append(
            f"{len(invalid_mask_angles)} position(s) have missing or invalid segmentation masks."
        )
    if unreadable_files:
        warnings.append(f"{len(unreadable_files)} unreadable image file(s) detected.")

    ready = len(valid_views) >= 4 and len(missing_angles) == 0 and valid_mask_count >= 4
    return {
        "scan_dir": str(root),
        "expected_count": expected_count,
        "captured_count": len(valid_views),
        "valid_mask_count": valid_mask_count,
        "missing_angles": missing_angles,
        "blurry_angles": blurry_angles,
        "invalid_mask_angles": invalid_mask_angles,
        "unreadable_files": unreadable_files,
        "complete": len(missing_angles) == 0 and len(valid_views) > 0,
        "ready_for_visual_hull": valid_mask_count >= 4,
        "ready_for_reconstruction": ready,
        "warnings": warnings,
        "views": valid_views,
    }
