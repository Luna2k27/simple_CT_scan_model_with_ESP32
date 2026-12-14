# Development Roadmap

## Milestone 1: Foundation — **COMPLETED**

- [x] Inspect workspace, Rust toolchain (`rustc 1.100.0`), and Python environment (`Python 3.14.4`)
- [x] Initialize Cargo dependencies (`eframe`, `egui`, `wgpu`, `serde`, `serde_json`, `toml`, `tokio`, `tracing`, `thiserror`, `anyhow`, `serialport`)
- [x] Implement layered modular architecture (`core`, `ui`, `modules`, `subsystems`, `utils`)
- [x] Implement persistent desktop shell (Sidebar, Topbar, Main Content, context-sensitive Inspector Panel, Bottom Status Panel with logs drawer)
- [x] Support Light and Dark themes
- [x] Implement reusable UI components (badges, headers, empty/loading/error states, viewport frame, confirmation dialog)
- [x] Create isolated Python virtual environment (`python_engine/.venv/`) and PowerShell setup/validation scripts
- [x] Implement versioned Rust↔Python JSON-Lines IPC (`v1.0`) with startup handshake verification
- [x] Create initial documentation (`README.md`, `ARCHITECTURE.md`, `ROADMAP.md`, `DEVELOPMENT.md`, `CHANGELOG.md`)
- [x] Verify Rust & Python tests and desktop startup

---

## Milestone 2: Camera Manager — **COMPLETED**

- [x] Real camera enumeration via OpenCV (`DirectShow` / `Media Foundation`) and `cv2-enumerate-cameras` without hardcoding index `0`
- [x] Persistent Python CV worker IPC (`detect_cameras`, `start_camera`, `update_camera_settings`, `stop_camera`)
- [x] Non-blocking real-time RGB24 TCP frame streaming to `egui::TextureHandle` in `Camera Studio`
- [x] Camera selection, connection, disconnection, and graceful stream loss handling
- [x] Resolution, FPS, and capability-gated brightness/contrast/exposure controls

## Milestone 3: Scanning — **COMPLETED**

- [x] `START SCAN` session lifecycle with camera-connection and writable-directory verification
- [x] Live camera viewfinder integrated directly into **Scanner** alongside step-by-step manual rotation guidance
- [x] Manual capture (button + `Space` shortcut) and Automatic Interval Capture with countdown & pause/resume
- [x] OpenCV/NumPy image quality assessment (Laplacian blur detection, brightness/exposure classification, and duplicate-frame warnings without silently discarding images)
- [x] Capture Gallery with PPM thumbnails, quality badges, per-frame deletion, and confirmation dialog on session cancellation
- [x] Dataset persistence (`data/scans/scan_NNN/images/`, `thumbnails/`, and `metadata.json`)

## Milestone 4: Reconstruction — **COMPLETED**

- [x] Image dataset validation (readability, count, blur checks, non-destructive target ROI mask generation from `target_bbox`)
- [x] `pycolmap` (COLMAP 4.2.1) SIFT feature extraction (`CameraMode.SINGLE`), exhaustive matching, and incremental SfM
- [x] Open3D (`0.20.0`) point cloud outlier removal, normal estimation, and selectable Poisson / Ball Pivoting surface meshing
- [x] Real stage progress reporting, cancellation (`cancel_task`), honest warning reporting, and saving `cloud_clean.ply`, `model.ply`, `model.obj`, and `report.json`

## Milestone 5: 3D Viewer — **COMPLETED**

- [x] Pure-Rust ASCII & binary little-endian PLY loader (`src/subsystems/ply_loader.rs`)
- [x] Interactive Point Cloud and shaded/wireframe Mesh rendering with XYZ axis gizmo and reference grid
- [x] Orbit, Pan, Zoom, Reset / Fit Camera controls
- [x] Saved scan dataset selector with one-click **Load 3D Model** and **Reconstruct 3D**
- [x] Model statistics, reconstruction report warnings in Inspector, and **Clear Model** with confirmation dialog & memory cleanup

## Milestone 6: Project and Export — **PENDING**

- [ ] Full `3DScannerProject/` persistence (`project.json`, `scans/`, `exports/`, `thumbnails/`)
- [ ] New, Open, Save, Save As, Rename, Duplicate/Delete Scan, Recent Projects
- [ ] Export validation for `PLY`, `OBJ`, `STL`, `GLB`, `GLTF`

## Milestone 7: Release — **PENDING**

- [ ] PyInstaller one-folder packaging of `python_engine` + COLMAP runtime dependencies
- [ ] `cargo build --release` Windows bundle & startup validation

---

## Known Limitations (Milestone 1)

1. **Camera, Scanning, Reconstruction, 3D Geometry Rendering, Project Archiving, and Export** are intentionally scaffolded as Milestone 1 foundation views; no simulated 3D reconstructions or fake cameras are presented.
2. **Python Version Note:** The host machine currently provides `Python 3.14.4` (and `uv` is installed). When installing `open3d` and `pycolmap` in Milestones 2–4, Python 3.11 is recommended for prebuilt binary wheel compatibility (`uv python install 3.11`).
3. **COLMAP CLI:** `colmap` is not currently installed on `PATH` and will be integrated/validated in Milestone 4.
