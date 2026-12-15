# Changelog

All notable changes to **3D Scanner Studio** will be documented in this file.

## [0.4.0-m4-m5] - 2026-12-14 (Milestones 4 & 5: 3D Reconstruction & Interactive 3D Viewer)

### Added
- Installed `pycolmap==4.2.1` and `open3d==0.20.0` in isolated `python_engine/.venv/`.
- Multi-stage photogrammetry reconstruction engine (`python_engine/src/scanner_engine/reconstruction_engine.py`) with dataset validation, non-destructive target ROI masking, COLMAP SIFT + exhaustive matching + incremental SfM, Open3D outlier removal + normal estimation + Poisson/Ball-Pivoting meshing, real stage progress, and cancellation.
- Pure-Rust PLY loader (`src/subsystems/ply_loader.rs`) and interactive **3D Viewer** (`src/modules/viewer3d.rs`) with Orbit/Pan/Zoom camera, Point Cloud & shaded/wireframe Mesh rendering, saved scan dataset selector, one-click **Reconstruct 3D**, report diagnostics in Inspector, and **Clear Model** memory cleanup.
- Additive blur-resilient **Multicolored Polyhedron Recognition & 3D Reconstruction** (`polyhedron_recognizer.py`, `polyhedron_reconstructor.py`): edge-preserving bilateral + unsharp preprocessing, CIE LAB chromaticity face clustering, polygon fitting, cross-view color-face matching, and half-space 3D colored mesh reconstruction while preserving the original scanning protocol and COLMAP pipeline untouched.

### Changed
- Removed translucent green interior fill from the target-lock rectangle (`src/ui/components/camera_view.rs`); locked and dragged target boxes now render as outline-only with a completely transparent interior.
- Upgraded `target_tracker.py` with rotation-invariant chromatic/foreground whole-object locking & tracking so clicking any single colored face locks the entire multicolored polyhedron (even against cluttered room/desk backgrounds) and stays locked throughout a 360° rotation as different colored faces rotate into view.
- Added `HorizontalRotationTracker` (`polyhedron_recognizer.py`) and horizontal-only 360° lateral-face reconstruction (`polyhedron_reconstructor.py`): tracks angular rotation (`0° -> 360°`) around the vertical axis, tracks discovered/captured lateral faces (default 4 for a cube; top/bottom faces excluded), triggers rotation-aware auto-capture and loop-closure pause, and reconstructs watertight colored 3D prisms from horizontal views while keeping the existing scanning protocol unchanged.
- Added **Auto-Lock** button, live **360° Horizontal Rotation Cycle** progress & face-swatch panel, and `Lateral Faces` count setting in `Scanner` and `Expanded Live Camera View`.
- Integrated live **Turntable Speed Controller (ULN2003)** over USB Serial (`115200` baud) in `src/subsystems/hardware.rs`, `src/ui/components/turntable_controls.rs`, `Scanner`, `Settings`, and `UNOCODE/stepper/stepper.ino` with COM port discovery, connect/disconnect, real-time `0.0–12.0 RPM` speed slider, `Start/Stop`, `CW/CCW` direction toggle, and speed presets.

## [0.3.0-m3] - 2026-12-14 (Milestone 3: Scanning)

### Added
- Multi-view scan session engine (`python_engine/src/scanner_engine/scan_manager.py`) supporting `start_capture_session`, `capture_frame`, `delete_captured_frame`, `finish_capture_session`, and `cancel_capture_session`.
- OpenCV/NumPy image quality checks: Laplacian sharpness/blur scoring, exposure assessment (`underexposed`/`good`/`overexposed`), and frame similarity duplicate warnings (images are never silently discarded).
- Interactive **Scanner** module (`src/modules/scanner.rs`) with enabled **START SCAN**, live viewfinder, dynamic manual-rotation guidance, `Space` capture shortcut, Automatic Interval Capture timer, Capture Gallery with thumbnails and Delete actions, and dataset persistence under `data/scans/scan_NNN/`.
- Click/drag **Target Lock** mode (`python_engine/src/scanner_engine/target_tracker.py` + `src/ui/components/camera_view.rs`) drawing a live green bounding box around the selected object, allowing instant re-selection of another target, ROI-aware quality scoring, target-aware auto-capture pausing when lost, and a **Zoom / Expand** full-window preview modal with zoom presets (`Fit`, `100%`, `150%`, `200%`).

## [0.2.0-m2] - 2026-12-14 (Milestone 2: Camera Manager)

### Added
- Real OS camera enumeration (`DirectShow` and `Media Foundation`) via `cv2-enumerate-cameras` + OpenCV in `python_engine/src/scanner_engine/camera_manager.py`.
- Persistent Rust ↔ Python worker client (`src/subsystems/vision.rs`) supporting `detect_cameras`, `start_camera`, `update_camera_settings`, `stop_camera`, and `camera_disconnected` events.
- Non-blocking localhost TCP binary RGB24 video receiver (`src/subsystems/camera.rs`) feeding live `egui::TextureHandle` frames into `Camera Studio` with real-time measured FPS, resolution/FPS configuration, and backend-capability-gated brightness/contrast/exposure controls.

## [0.1.0] - 2026-12-14 (Milestone 1: Foundation)

### Added
- Modular Rust desktop application shell built with `eframe`, `egui`, and `wgpu`:
  - Collapsible left **Sidebar** (`Workspace`, `Camera Studio`, `Scanner`, `3D Viewer`, `Project Manager`, `Export`, `Settings`, `About`)
  - **Topbar** with logo, project name, Save trigger, system status badge, Inspector toggle, Light/Dark theme switch, and Settings shortcut
  - Context-sensitive right **Inspector Panel** driven per-module via `AppModule::inspector_ui`
  - **Bottom Status Panel** displaying active operation, determinate/indeterminate progress, camera status, Python engine status, recent logs drawer, and error indicator
- Light and Dark theme palettes (`src/ui/theme.rs`) and reusable UI components (headers, status badges, empty/loading/error states, viewport frame, confirmation dialog).
- Decoupled domain subsystems (`src/subsystems/`): `camera`, `scanning`, `vision`, `reconstruction`, `rendering`, `storage`, `export`, and `hardware`.
- Isolated Python engine (`python_engine/.venv/`) with versioned JSON-Lines IPC protocol (`v1.0`) and PowerShell environment scripts (`scripts/`).
- Project documentation: `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/DEVELOPMENT.md`, and `CHANGELOG.md`.
