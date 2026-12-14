# Architecture

**3D Scanner Studio** uses a layered, modular desktop architecture separating UI rendering, shell state, domain subsystems, and out-of-process Python computer vision workers.

---

## 1. System Layers

```text
+-------------------------------------------------------------------+
|                      UI Shell (src/ui/)                           |
|  Topbar | Collapsible Sidebar | Main Canvas | Inspector | Status  |
+---------------------------------+---------------------------------+
                                  | ModuleContext + EventBus
+---------------------------------v---------------------------------+
|                    Studio Modules (src/modules/)                  |
|  Workspace | Camera Studio | Scanner | 3D Viewer | Project | ...  |
+---------------------------------+---------------------------------+
                                  |
+---------------------------------v---------------------------------+
|                 Domain Subsystems (src/subsystems/)               |
|  camera | scanning | vision | reconstruction | rendering | ...    |
+---------------------------------+---------------------------------+
                                  | JSON-Lines over stdin/stdout
+---------------------------------v---------------------------------+
|             Isolated Python Worker (python_engine/)               |
|  python_engine/.venv -> scanner_engine.worker (protocol v1.0)     |
+-------------------------------------------------------------------+
```

### Layer Responsibilities

1. **Core (`src/core/`):**
   - `app_state.rs`: Compact shared state (`ThemeMode`, `SystemStatus`, `OperationProgress`, `CameraConnectionStatus`, `PythonEngineStatus`, `HardwareConnectionStatus`, `ProjectSummary`, recent logs, confirmation dialog state).
   - `module_interface.rs` & `module_registry.rs`: `AppModule` trait requiring both `ui(...)` (main canvas) and `inspector_ui(...)` (right Inspector Panel), registered dynamically by string ID.
   - `events.rs`: Decoupled FIFO `EventBus` and `AppEvent` enum.
   - `task_manager.rs`: Multi-threaded `tokio` background runner streaming determinate (`Some(0.0..=1.0)`) or indeterminate (`None`) progress to the UI via `mpsc` + `egui::Context::request_repaint()`.
   - `config.rs` & `error.rs`: TOML configuration (`config/default.toml`) and `thiserror` error types.

2. **UI Shell & Reusable Components (`src/ui/`):**
   - `theme.rs`: Light and Dark `ThemePalette` + `apply_theme`.
   - `topbar.rs`, `sidebar.rs`, `inspector.rs`, `workspace.rs`, `statusbar.rs`.
   - `components/`: `vector_icon.rs`, `panel_header.rs`, `status_badge.rs`, `empty_state.rs`, `loading_state.rs`, `error_state.rs`, `viewport_frame.rs`, `confirm_dialog.rs`.

3. **Domain Subsystems (`src/subsystems/`):**
   - `camera.rs`: Camera discovery/connection data structures & settings (Milestone 2).
   - `scanning.rs`: Scan mode definitions (`ManualPhotogrammetry`, `AutoInterval`, future `LaserTriangulation` / `StructuredLight`) (Milestone 3).
   - `vision.rs`: Rust↔Python process launcher & JSON-Lines IPC client (`EngineRequest`, `EngineResponse`, `PROTOCOL_VERSION = "1.0"`).
   - `reconstruction.rs`: 8-stage photogrammetry pipeline model (Milestone 4).
   - `rendering.rs`: 3D viewer layer/shading configuration backed by `eframe` `wgpu` (`RenderState`) (Milestone 5).
   - `storage.rs`: `3DScannerProject` manifest schema & directory management (Milestone 6).
   - `export.rs`: `PLY`, `OBJ`, `STL`, `GLB`, `GLTF` format capability definitions (Milestone 6).
   - `hardware.rs`: `serialport` discovery foundation for future Arduino/turntable/laser extensions.

---

## 2. Rust ↔ Python Communication Protocol (v1.0)

- **Transport:** Local subprocess (`python_engine/.venv/Scripts/python.exe -m scanner_engine.worker`) communicating via **JSON Lines** over `stdin`/`stdout`.
- **Large Payloads:** Images, point clouds, and meshes are never sent inline through JSON; file paths within `3DScannerProject/` are passed instead.
- **Request Schema:**
  ```json
  {"id":"init-1","command":"initialize_engine","protocol_version":"1.0","payload":{}}
  ```
- **Response / Event Schema:**
  ```json
  {"id":"init-1","event":"engine_initialized","ok":true,"protocol_version":"1.0","payload":{"engine_version":"0.1.0","protocol_version":"1.0","python_version":"3.14.4"},"error":null}
  ```
- **Supported in Milestone 1:** `initialize_engine`, `ping`, `shutdown`. Commands for Milestones 2–6 return a structured `NOT_IMPLEMENTED_IN_MILESTONE_1` error cleanly.
