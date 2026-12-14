"""Long-running JSON-Lines worker process for 3D Scanner Studio."""

from __future__ import annotations

import sys
import threading
from typing import TextIO

from scanner_engine import PROTOCOL_VERSION, __version__
from scanner_engine.camera_manager import CameraSessionManager, discover_cameras
from scanner_engine.protocol import EngineRequest, EngineResponse
from scanner_engine.reconstruction_engine import ReconstructionManager
from scanner_engine.scan_manager import ScanSessionManager

MILESTONE_6_COMMANDS = {"export_model"}


class WorkerRuntime:
    def __init__(self, stdout: TextIO) -> None:
        self._stdout = stdout
        self._write_lock = threading.Lock()
        self.camera = CameraSessionManager(emit_event=self.emit)
        self.scanner = ScanSessionManager()
        self.reconstructor = ReconstructionManager(emit_event=self.emit)

    def emit(self, response: EngineResponse) -> None:
        line = response.to_json_line()
        with self._write_lock:
            self._stdout.write(line + "\n")
            self._stdout.flush()

    def handle_request(self, req: EngineRequest) -> tuple[EngineResponse, bool]:
        """Handles a single protocol request. Returns (response, should_exit)."""
        if req.protocol_version != PROTOCOL_VERSION:
            return (
                EngineResponse(
                    id=req.id,
                    event="protocol_error",
                    ok=False,
                    error={
                        "code": "PROTOCOL_VERSION_MISMATCH",
                        "message": (
                            f"Expected protocol_version {PROTOCOL_VERSION}, "
                            f"got {req.protocol_version}"
                        ),
                    },
                ),
                False,
            )

        if req.command == "initialize_engine":
            return (
                EngineResponse(
                    id=req.id,
                    event="engine_initialized",
                    ok=True,
                    payload={
                        "engine_version": __version__,
                        "protocol_version": PROTOCOL_VERSION,
                        "python_version": sys.version.split()[0],
                        "executable": sys.executable,
                        "milestone": "4_reconstruction",
                    },
                ),
                False,
            )

        if req.command == "ping":
            return (
                EngineResponse(
                    id=req.id,
                    event="pong",
                    ok=True,
                    payload={"status": "ready"},
                ),
                False,
            )

        if req.command == "detect_cameras":
            devices = [d.to_dict() for d in discover_cameras()]
            return (
                EngineResponse(
                    id=req.id,
                    event="cameras_detected",
                    ok=True,
                    payload={"cameras": devices},
                ),
                False,
            )

        if req.command == "start_camera":
            device_id = req.payload.get("device_id")
            if not isinstance(device_id, str) or not device_id:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "INVALID_ARGUMENT",
                            "message": "Missing required string field 'device_id'",
                        },
                    ),
                    False,
                )
            width = int(req.payload.get("width", 1280))
            height = int(req.payload.get("height", 720))
            fps = int(req.payload.get("fps", 30))
            try:
                info = self.camera.start(device_id=device_id, width=width, height=height, fps=fps)
                return (
                    EngineResponse(
                        id=req.id,
                        event="camera_started",
                        ok=True,
                        payload=info,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "CAMERA_START_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "update_camera_settings":
            try:
                updated = self.camera.update_settings(
                    brightness=req.payload.get("brightness"),
                    contrast=req.payload.get("contrast"),
                    exposure=req.payload.get("exposure"),
                )
                return (
                    EngineResponse(
                        id=req.id,
                        event="camera_settings_updated",
                        ok=True,
                        payload={"controls": updated},
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "CAMERA_SETTINGS_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "stop_camera":
            self.camera.stop()
            return (
                EngineResponse(
                    id=req.id,
                    event="camera_stopped",
                    ok=True,
                    payload={},
                ),
                False,
            )

        if req.command == "lock_target_point":
            frame = self.camera.get_latest_bgr_frame()
            if frame is None:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "TARGET_LOCK_FAILED",
                            "message": "Start a camera before locking onto a target.",
                        },
                    ),
                    False,
                )
            try:
                nx = float(req.payload["x"])
                ny = float(req.payload["y"])
                state = self.camera.tracker.select_point(frame, nx, ny)
                self.camera.rotation_tracker.reset()
                return (
                    EngineResponse(
                        id=req.id,
                        event="target_locked",
                        ok=True,
                        payload=state,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "TARGET_LOCK_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "lock_target_box":
            frame = self.camera.get_latest_bgr_frame()
            if frame is None:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "TARGET_LOCK_FAILED",
                            "message": "Start a camera before locking onto a target.",
                        },
                    ),
                    False,
                )
            try:
                state = self.camera.tracker.select_box(
                    frame,
                    float(req.payload["x"]),
                    float(req.payload["y"]),
                    float(req.payload["w"]),
                    float(req.payload["h"]),
                )
                self.camera.rotation_tracker.reset()
                return (
                    EngineResponse(
                        id=req.id,
                        event="target_locked",
                        ok=True,
                        payload=state,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "TARGET_LOCK_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "clear_target":
            state = self.camera.tracker.clear()
            self.camera.rotation_tracker.reset()
            return (
                EngineResponse(
                    id=req.id,
                    event="target_cleared",
                    ok=True,
                    payload=state,
                ),
                False,
            )

        if req.command == "set_polyhedron_recognition":
            enabled = bool(req.payload.get("enabled", False))
            raw_expected = req.payload.get("expected_lateral_faces")
            expected_faces = int(raw_expected) if raw_expected is not None else None
            state = self.camera.set_polyhedron_mode(
                enabled, expected_lateral_faces=expected_faces
            )
            return (
                EngineResponse(
                    id=req.id,
                    event="polyhedron_mode_updated",
                    ok=True,
                    payload=state,
                ),
                False,
            )

        if req.command == "start_capture_session":
            session_dir = req.payload.get("session_dir")
            scan_id = req.payload.get("scan_id")
            mode = str(req.payload.get("mode", "manual_photogrammetry"))
            blur_threshold = float(req.payload.get("blur_threshold", 80.0))
            if not isinstance(session_dir, str) or not session_dir or not isinstance(scan_id, str) or not scan_id:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "SCAN_SESSION_FAILED",
                            "message": "Missing required 'session_dir' or 'scan_id'",
                        },
                    ),
                    False,
                )
            if not self.camera.is_running:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "SCAN_SESSION_FAILED",
                            "message": "Camera must be connected and streaming before starting a scan.",
                        },
                    ),
                    False,
                )
            try:
                info = self.scanner.start_session(
                    session_dir=session_dir,
                    scan_id=scan_id,
                    mode=mode,
                    camera_info=self.camera.active_camera_info(),
                    blur_threshold=blur_threshold,
                )
                self.camera.rotation_tracker.reset()
                return (
                    EngineResponse(
                        id=req.id,
                        event="scan_session_started",
                        ok=True,
                        payload=info,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "SCAN_SESSION_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "capture_frame":
            blur_threshold = req.payload.get("blur_threshold")
            frame = self.camera.get_latest_bgr_frame()
            if frame is None:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "SCAN_CAPTURE_FAILED",
                            "message": "No live camera frame available. Verify camera stream is active.",
                        },
                    ),
                    False,
                )
            try:
                captured = self.scanner.capture_frame(
                    frame,
                    blur_threshold=blur_threshold,
                    target_bbox=self.camera.tracker.current_bbox(),
                    polyhedron_detection=self.camera.last_polyhedron_detection(),
                )
                self.camera.mark_polyhedron_frame_captured()
                return (
                    EngineResponse(
                        id=req.id,
                        event="frame_captured",
                        ok=True,
                        payload=captured,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "SCAN_CAPTURE_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "delete_captured_frame":
            frame_id = req.payload.get("frame_id")
            if not isinstance(frame_id, str) or not frame_id:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "SCAN_DELETE_FAILED", "message": "Missing 'frame_id'"},
                    ),
                    False,
                )
            try:
                res = self.scanner.delete_frame(frame_id)
                return (
                    EngineResponse(
                        id=req.id,
                        event="frame_deleted",
                        ok=True,
                        payload=res,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "SCAN_DELETE_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "finish_capture_session":
            try:
                res = self.scanner.finish_session()
                return (
                    EngineResponse(
                        id=req.id,
                        event="scan_session_finished",
                        ok=True,
                        payload=res,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "SCAN_FINISH_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "cancel_capture_session":
            res = self.scanner.cancel_session()
            return (
                EngineResponse(
                    id=req.id,
                    event="scan_session_cancelled",
                    ok=True,
                    payload=res,
                ),
                False,
            )

        if req.command == "start_reconstruction":
            scan_dir = req.payload.get("scan_dir")
            mesh_method = str(req.payload.get("mesh_method", "poisson"))
            use_target_masks = bool(req.payload.get("use_target_masks", True))
            pipeline = str(req.payload.get("pipeline", "standard"))
            if not isinstance(scan_dir, str) or not scan_dir:
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={
                            "code": "RECONSTRUCTION_FAILED",
                            "message": "Missing required string field 'scan_dir'",
                        },
                    ),
                    False,
                )
            try:
                started = self.reconstructor.start(
                    req_id=req.id,
                    scan_dir=scan_dir,
                    mesh_method=mesh_method,
                    use_target_masks=use_target_masks,
                    pipeline=pipeline,
                )
                return (
                    EngineResponse(
                        id=req.id,
                        event="reconstruction_started",
                        ok=True,
                        payload=started,
                    ),
                    False,
                )
            except Exception as exc:  # noqa: BLE001
                return (
                    EngineResponse(
                        id=req.id,
                        event="error",
                        ok=False,
                        error={"code": "RECONSTRUCTION_FAILED", "message": str(exc)},
                    ),
                    False,
                )

        if req.command == "cancel_task":
            cancelled = self.reconstructor.cancel()
            return (
                EngineResponse(
                    id=req.id,
                    event="task_cancel_requested",
                    ok=True,
                    payload={"was_running": cancelled},
                ),
                False,
            )

        if req.command == "shutdown":
            self.reconstructor.cancel()
            self.camera.stop()
            return (
                EngineResponse(
                    id=req.id,
                    event="engine_shutdown",
                    ok=True,
                    payload={"status": "stopped"},
                ),
                True,
            )

        if req.command in MILESTONE_6_COMMANDS:
            return (
                EngineResponse(
                    id=req.id,
                    event="error",
                    ok=False,
                    error={
                        "code": "NOT_IMPLEMENTED_IN_MILESTONE_4",
                        "message": f"Command '{req.command}' is scheduled for Milestone 6.",
                    },
                ),
                False,
            )

        return (
            EngineResponse(
                id=req.id,
                event="error",
                ok=False,
                error={
                    "code": "UNKNOWN_COMMAND",
                    "message": f"Unsupported command '{req.command}'.",
                },
            ),
            False,
        )


def run_worker(stdin: TextIO = sys.stdin, stdout: TextIO = sys.stdout) -> int:
    runtime = WorkerRuntime(stdout=stdout)
    try:
        for raw_line in stdin:
            line = raw_line.strip()
            if not line:
                continue
            try:
                req = EngineRequest.from_json_line(line)
            except Exception as exc:  # noqa: BLE001
                runtime.emit(
                    EngineResponse(
                        id="unknown",
                        event="error",
                        ok=False,
                        error={"code": "INVALID_REQUEST", "message": str(exc)},
                    )
                )
                continue

            resp, should_exit = runtime.handle_request(req)
            runtime.emit(resp)
            if should_exit:
                break
    finally:
        runtime.camera.stop()
    return 0


def main() -> int:
    return run_worker()


if __name__ == "__main__":
    raise SystemExit(main())
