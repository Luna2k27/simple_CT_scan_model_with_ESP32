"""Camera discovery, capture streaming, and hardware control probing via OpenCV."""

from __future__ import annotations

import math
import socket
import struct
import threading
import time
from dataclasses import dataclass
from typing import Any, Callable

import cv2

try:
    from cv2_enumerate_cameras import enumerate_cameras as _enumerate_cameras
except ImportError:  # pragma: no cover
    _enumerate_cameras = None

from scanner_engine.polyhedron_recognizer import (
    HorizontalRotationTracker,
    PolyhedronRecognizer,
)
from scanner_engine.protocol import EngineResponse
from scanner_engine.target_tracker import TargetTracker

FRAME_HEADER = struct.Struct("<III")


@dataclass
class CameraDescriptor:
    device_id: str
    index: int
    name: str
    backend: str
    backend_id: int
    vid: int | None = None
    pid: int | None = None

    def to_dict(self) -> dict[str, Any]:
        return {
            "device_id": self.device_id,
            "index": self.index,
            "name": self.name,
            "backend": self.backend,
            "backend_id": self.backend_id,
            "vid": self.vid,
            "pid": self.pid,
        }


def parse_device_id(device_id: str) -> tuple[str, int, int]:
    """Parses '<backend>:<index>' into (backend_name, cv2_backend_id, index)."""
    parts = device_id.split(":", 1)
    if len(parts) != 2:
        raise ValueError(f"Invalid camera device_id '{device_id}', expected '<backend>:<index>'")
    backend_name, raw_idx = parts
    index = int(raw_idx)
    if backend_name == "dshow":
        return ("DirectShow", cv2.CAP_DSHOW, index)
    if backend_name == "msmf":
        return ("Media Foundation", cv2.CAP_MSMF, index)
    if backend_name == "any":
        return ("Auto", cv2.CAP_ANY, index)
    raise ValueError(f"Unsupported camera backend '{backend_name}'")


def discover_cameras() -> list[CameraDescriptor]:
    """Enumerates connected OS video capture devices across DirectShow and Media Foundation."""
    discovered: list[CameraDescriptor] = []
    seen_ids: set[str] = set()

    if _enumerate_cameras is not None:
        backend_specs = [
            ("dshow", "DirectShow", getattr(cv2, "CAP_DSHOW", 700)),
            ("msmf", "Media Foundation", getattr(cv2, "CAP_MSMF", 1400)),
        ]
        for prefix, label, backend_id in backend_specs:
            try:
                cams = _enumerate_cameras(backend_id)
            except Exception:
                continue
            for cam in cams:
                dev_id = f"{prefix}:{cam.index}"
                if dev_id in seen_ids:
                    continue
                seen_ids.add(dev_id)
                discovered.append(
                    CameraDescriptor(
                        device_id=dev_id,
                        index=int(cam.index),
                        name=f"{cam.name} [{label} #{cam.index}]",
                        backend=label,
                        backend_id=int(backend_id),
                        vid=int(cam.vid) if cam.vid is not None else None,
                        pid=int(cam.pid) if cam.pid is not None else None,
                    )
                )
        return discovered

    # Fallback probe if cv2-enumerate-cameras is unavailable on the current platform.
    for index in range(6):
        cap = cv2.VideoCapture(index)
        if cap.isOpened():
            discovered.append(
                CameraDescriptor(
                    device_id=f"any:{index}",
                    index=index,
                    name=f"Camera #{index} [Auto]",
                    backend="Auto",
                    backend_id=int(cv2.CAP_ANY),
                )
            )
            cap.release()

    return discovered


def select_sharpest_frame(
    frames: list[Any],
    roi_bbox: list[float] | None = None,
) -> tuple[Any, float, list[float]]:
    """Selects the sharpest BGR frame from a burst using Laplacian variance."""
    if not frames:
        raise ValueError("Cannot select sharpest frame from an empty burst")

    best_idx = 0
    best_score = -1.0
    scores: list[float] = []

    for idx, frame in enumerate(frames):
        region = frame
        if roi_bbox and len(roi_bbox) == 4:
            fh, fw = frame.shape[:2]
            rx = max(0, int(round(roi_bbox[0] * fw)))
            ry = max(0, int(round(roi_bbox[1] * fh)))
            rw = max(16, int(round(roi_bbox[2] * fw)))
            rh = max(16, int(round(roi_bbox[3] * fh)))
            crop = frame[ry : min(fh, ry + rh), rx : min(fw, rx + rw)]
            if crop.size > 0 and crop.shape[0] >= 16 and crop.shape[1] >= 16:
                region = crop

        gray = cv2.cvtColor(region, cv2.COLOR_BGR2GRAY)
        score = float(cv2.Laplacian(gray, cv2.CV_64F).var())
        scores.append(round(score, 2))
        if score > best_score:
            best_score = score
            best_idx = idx

    return frames[best_idx], round(best_score, 2), scores


def _probe_property(cap: cv2.VideoCapture, prop_id: int) -> dict[str, Any]:
    """Queries an OpenCV property and verifies whether the backend actually reports a value."""
    try:
        value = float(cap.get(prop_id))
    except Exception:
        return {"supported": False, "value": 0.0}

    if math.isnan(value) or math.isinf(value):
        return {"supported": False, "value": 0.0}

    # OpenCV backends often return -1.0 for unsupported controls; verify via set(current).
    if value == -1.0:
        return {"supported": False, "value": 0.0}

    return {"supported": True, "value": value}


class CameraSessionManager:
    """Manages an active non-blocking OpenCV capture loop streaming RGB24 frames over localhost TCP."""

    def __init__(self, emit_event: Callable[[EngineResponse], None]) -> None:
        self._emit_event = emit_event
        self._lock = threading.Lock()
        self._stop_event = threading.Event()
        self._thread: threading.Thread | None = None
        self._cap: cv2.VideoCapture | None = None
        self._server_sock: socket.socket | None = None
        self._active_device_id: str | None = None
        self._active_device_info: dict[str, Any] | None = None
        self._frame_lock = threading.Lock()
        self._frame_cond = threading.Condition(self._frame_lock)
        self._latest_bgr_frame: Any = None
        self._latest_frame_seq: int = 0
        self.tracker = TargetTracker()
        self.polyhedron_mode: bool = False
        self.polyhedron_recognizer = PolyhedronRecognizer()
        self.rotation_tracker = HorizontalRotationTracker(expected_lateral_faces=4)
        self._last_polyhedron_detection: dict[str, Any] | None = None

    def set_polyhedron_mode(
        self, enabled: bool, expected_lateral_faces: int | None = None
    ) -> dict[str, Any]:
        with self._lock:
            changed_enabled = self.polyhedron_mode != bool(enabled)
            self.polyhedron_mode = bool(enabled)
            if not self.polyhedron_mode:
                self._last_polyhedron_detection = None
        if expected_lateral_faces is not None:
            self.rotation_tracker.set_expected_lateral_faces(expected_lateral_faces)
        elif changed_enabled:
            self.rotation_tracker.reset()
        return {
            "enabled": self.polyhedron_mode,
            "expected_lateral_faces": self.rotation_tracker.expected_lateral_faces,
        }

    def mark_polyhedron_frame_captured(self) -> None:
        det = self.last_polyhedron_detection()
        if det is None:
            return
        visible_ids = det.get("visible_global_ids") or []
        if isinstance(visible_ids, list):
            self.rotation_tracker.mark_captured([int(v) for v in visible_ids])

    def last_polyhedron_detection(self) -> dict[str, Any] | None:
        with self._lock:
            if not self.polyhedron_mode or self._last_polyhedron_detection is None:
                return None
            return dict(self._last_polyhedron_detection)

    @property
    def is_running(self) -> bool:
        with self._lock:
            return self._thread is not None and self._thread.is_alive()

    def get_latest_bgr_frame(self) -> Any:
        """Returns a copy of the most recent full-resolution BGR frame, or None."""
        with self._frame_lock:
            if self._latest_bgr_frame is None:
                return None
            return self._latest_bgr_frame.copy()

    def capture_burst_bgr(
        self,
        count: int = 5,
        timeout_s: float = 2.0,
    ) -> list[Any]:
        """Collects up to `count` distinct fresh BGR frames from the live stream."""
        target = max(1, int(count))
        deadline = time.monotonic() + max(0.2, float(timeout_s))
        frames: list[Any] = []
        last_seq = -1

        with self._frame_cond:
            if self._latest_bgr_frame is None:
                return []
            frames.append(self._latest_bgr_frame.copy())
            last_seq = self._latest_frame_seq

            while len(frames) < target:
                rem = deadline - time.monotonic()
                if rem <= 0.0:
                    break
                self._frame_cond.wait(timeout=rem)
                if self._latest_bgr_frame is not None and self._latest_frame_seq != last_seq:
                    frames.append(self._latest_bgr_frame.copy())
                    last_seq = self._latest_frame_seq
        return frames

    def active_camera_info(self) -> dict[str, Any] | None:
        with self._lock:
            return dict(self._active_device_info) if self._active_device_info else None

    def start(
        self,
        device_id: str,
        width: int = 1280,
        height: int = 720,
        fps: int = 30,
    ) -> dict[str, Any]:
        self.stop()

        backend_label, backend_id, index = parse_device_id(device_id)
        cap = cv2.VideoCapture(index, backend_id)
        if not cap.isOpened():
            cap.release()
            raise RuntimeError(
                f"Unable to open camera '{device_id}' ({backend_label}). "
                "It may be disconnected or already in use by another application."
            )

        # Many USB 2.0 webcams only reach ~10 FPS at 720p with uncompressed YUY2;
        # requesting MJPG must happen before the resolution change to take effect.
        cap.set(cv2.CAP_PROP_FOURCC, float(cv2.VideoWriter_fourcc(*"MJPG")))
        cap.set(cv2.CAP_PROP_FRAME_WIDTH, float(width))
        cap.set(cv2.CAP_PROP_FRAME_HEIGHT, float(height))
        cap.set(cv2.CAP_PROP_FPS, float(fps))

        # Grab one initial frame to confirm the stream produces valid images.
        ok, frame = cap.read()
        if not ok or frame is None:
            cap.release()
            raise RuntimeError(
                f"Camera '{device_id}' opened but failed to deliver an initial frame."
            )

        actual_h, actual_w = frame.shape[:2]
        reported_fps = float(cap.get(cv2.CAP_PROP_FPS))
        actual_fps = int(reported_fps) if reported_fps > 0 else int(fps)

        controls = {
            "brightness": _probe_property(cap, cv2.CAP_PROP_BRIGHTNESS),
            "contrast": _probe_property(cap, cv2.CAP_PROP_CONTRAST),
            "exposure": _probe_property(cap, cv2.CAP_PROP_EXPOSURE),
            "focus": _probe_property(cap, cv2.CAP_PROP_FOCUS),
            "autofocus": _probe_property(cap, cv2.CAP_PROP_AUTOFOCUS),
        }

        server_sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        server_sock.bind(("127.0.0.1", 0))
        server_sock.listen(1)
        server_sock.settimeout(0.5)
        stream_port = int(server_sock.getsockname()[1])

        self._stop_event.clear()
        with self._frame_cond:
            self._latest_bgr_frame = frame.copy()
            self._latest_frame_seq += 1
            self._frame_cond.notify_all()

        info = {
            "device_id": device_id,
            "backend": backend_label,
            "stream_host": "127.0.0.1",
            "stream_port": stream_port,
            "actual_width": int(actual_w),
            "actual_height": int(actual_h),
            "actual_fps": actual_fps,
            "controls": controls,
        }

        with self._lock:
            self._cap = cap
            self._server_sock = server_sock
            self._active_device_id = device_id
            self._active_device_info = info
            self._thread = threading.Thread(
                target=self._capture_loop,
                args=(device_id, cap, server_sock, frame),
                name="scanner-camera-capture",
                daemon=True,
            )
            self._thread.start()

        return info

    def update_settings(
        self,
        brightness: float | None = None,
        contrast: float | None = None,
        exposure: float | None = None,
        focus: float | None = None,
        autofocus: float | None = None,
    ) -> dict[str, Any]:
        with self._lock:
            cap = self._cap
            if cap is None or not cap.isOpened():
                raise RuntimeError("No active camera connected")

            if brightness is not None:
                cap.set(cv2.CAP_PROP_BRIGHTNESS, float(brightness))
            if contrast is not None:
                cap.set(cv2.CAP_PROP_CONTRAST, float(contrast))
            if exposure is not None:
                cap.set(cv2.CAP_PROP_EXPOSURE, float(exposure))
            if autofocus is not None:
                cap.set(cv2.CAP_PROP_AUTOFOCUS, float(autofocus))
            if focus is not None:
                cap.set(cv2.CAP_PROP_AUTOFOCUS, 0.0)
                cap.set(cv2.CAP_PROP_FOCUS, float(focus))

            return {
                "brightness": _probe_property(cap, cv2.CAP_PROP_BRIGHTNESS),
                "contrast": _probe_property(cap, cv2.CAP_PROP_CONTRAST),
                "exposure": _probe_property(cap, cv2.CAP_PROP_EXPOSURE),
                "focus": _probe_property(cap, cv2.CAP_PROP_FOCUS),
                "autofocus": _probe_property(cap, cv2.CAP_PROP_AUTOFOCUS),
            }

    def stop(self) -> bool:
        self._stop_event.set()
        with self._lock:
            thread = self._thread
            server_sock = self._server_sock
            cap = self._cap
            was_active = thread is not None or cap is not None
            self._thread = None
            self._server_sock = None
            self._cap = None
            self._active_device_id = None
            self._active_device_info = None
        with self._frame_lock:
            self._latest_bgr_frame = None
        self.tracker.clear()
        self.rotation_tracker.reset()
        with self._lock:
            self._last_polyhedron_detection = None

        if server_sock is not None:
            try:
                server_sock.close()
            except OSError:
                pass

        if thread is not None and thread.is_alive():
            thread.join(timeout=2.0)

        if cap is not None:
            try:
                cap.release()
            except Exception:
                pass

        return was_active

    def _capture_loop(
        self,
        device_id: str,
        cap: cv2.VideoCapture,
        server_sock: socket.socket,
        initial_frame: Any,
    ) -> None:
        client_sock: socket.socket | None = None
        consecutive_failures = 0
        pending_frame = initial_frame
        last_target_emit = 0.0
        last_poly_emit = 0.0

        try:
            # Wait briefly for Rust viewer client to connect to the localhost TCP stream.
            while not self._stop_event.is_set() and client_sock is None:
                try:
                    conn, _ = server_sock.accept()
                    conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                    client_sock = conn
                except TimeoutError:
                    continue
                except OSError:
                    return

            while not self._stop_event.is_set() and client_sock is not None:
                if pending_frame is not None:
                    frame = pending_frame
                    pending_frame = None
                    ok = True
                else:
                    ok, frame = cap.read()

                if not ok or frame is None:
                    consecutive_failures += 1
                    if consecutive_failures >= 15:
                        self._emit_event(
                            EngineResponse(
                                id="stream",
                                event="camera_disconnected",
                                ok=False,
                                error={
                                    "code": "CAMERA_DISCONNECTED",
                                    "message": f"Lost video stream from camera '{device_id}'",
                                },
                            )
                        )
                        break
                    time.sleep(0.02)
                    continue

                consecutive_failures = 0
                with self._frame_cond:
                    self._latest_bgr_frame = frame
                    self._latest_frame_seq += 1
                    self._frame_cond.notify_all()

                if self.tracker.is_locked:
                    tracked = self.tracker.update(frame)
                    now = time.monotonic()
                    if tracked is not None and (now - last_target_emit) >= 0.065:
                        last_target_emit = now
                        self._emit_event(
                            EngineResponse(
                                id="tracker",
                                event="target_updated",
                                ok=True,
                                payload=tracked,
                            )
                        )

                if self.polyhedron_mode:
                    now_poly = time.monotonic()
                    if (now_poly - last_poly_emit) >= 0.16:
                        last_poly_emit = now_poly
                        det_obj = self.polyhedron_recognizer.detect(
                            frame, roi_bbox=self.tracker.current_bbox()
                        )
                        rot_state = self.rotation_tracker.update(det_obj)
                        det = {**det_obj.to_dict(), **rot_state}
                        with self._lock:
                            self._last_polyhedron_detection = det
                        self._emit_event(
                            EngineResponse(
                                id="polyhedron",
                                event="polyhedron_detected",
                                ok=True,
                                payload=det,
                            )
                        )

                rgb = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
                h, w = rgb.shape[:2]
                payload = rgb.tobytes()
                header = FRAME_HEADER.pack(int(w), int(h), len(payload))
                try:
                    client_sock.sendall(header + payload)
                except OSError:
                    break
        finally:
            if client_sock is not None:
                try:
                    client_sock.close()
                except OSError:
                    pass
