"""Multi-view scan session management, quality assessment, and dataset persistence."""

from __future__ import annotations

import datetime
import json
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

import cv2
import numpy as np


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
        self._thumbs_dir: Path | None = None
        self._mode: str = "manual_photogrammetry"
        self._camera_info: dict[str, Any] = {}
        self._status: str = "idle"
        self._created_utc: str = ""
        self._frame_seq: int = 0
        self._frames: list[CapturedFrameRecord] = []
        self._prev_gray_small: np.ndarray | None = None
        self._blur_threshold: float = 80.0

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
    ) -> dict[str, Any]:
        root = Path(session_dir)
        images_dir = root / "images"
        thumbs_dir = root / "thumbnails"

        try:
            images_dir.mkdir(parents=True, exist_ok=True)
            thumbs_dir.mkdir(parents=True, exist_ok=True)
            probe = images_dir / ".write_check"
            probe.write_text("ok", encoding="utf-8")
            probe.unlink(missing_ok=True)
        except OSError as exc:
            raise RuntimeError(f"Capture directory '{root}' is not writable: {exc}") from exc

        self._scan_id = scan_id
        self._session_dir = root
        self._images_dir = images_dir
        self._thumbs_dir = thumbs_dir
        self._mode = mode
        self._camera_info = dict(camera_info or {})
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
            "mode": mode,
            "status": self._status,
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

    def delete_frame(self, frame_id: str) -> dict[str, Any]:
        if not self._frames:
            raise RuntimeError("No captured frames to delete")

        idx = next((i for i, f in enumerate(self._frames) if f.frame_id == frame_id), None)
        if idx is None:
            raise RuntimeError(f"Frame '{frame_id}' not found in active session")

        removed = self._frames.pop(idx)
        for raw_path in (removed.image_path, removed.thumbnail_path):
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
            "image_count": len(self._frames),
            "images": [asdict(f) for f in self._frames],
        }
        meta_path = self._session_dir / "metadata.json"
        meta_path.write_text(json.dumps(meta, indent=2), encoding="utf-8")
