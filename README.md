# 3D Scanner Studio

**3D Scanner Studio** is a modular Rust desktop application foundation for a DIY 3D laser scanning workstation. Built with `egui`, `eframe`, and `wgpu`, it provides a lightweight, responsive engineering workspace with decoupled modules, internal event messaging, asynchronous background tasks, TOML configuration, structured logging, and offline-ready serial hardware services.

> **Scope of v0.1.0:** This release establishes the foundational desktop shell, module architecture, shared state, event bus, background task manager, and independent placeholder views for all planned features. Complete camera capture, laser line extraction, 3D reconstruction, and motor firmware protocols are intentionally left as extensible placeholders.

---

## Technology Stack

- **Language:** Rust (2021 edition, stable toolchain)
- **GUI & Desktop Integration:** `egui` + `eframe` (`wgpu` renderer via `egui-wgpu`)
- **Serialization & Configuration:** `serde` + `toml` (`config/default.toml`)
- **Logging:** `tracing` + `tracing-subscriber`
- **Error Handling:** `thiserror` (domain errors) + `anyhow` (application bootstrap)
- **Async Background Workers:** `tokio` (multi-threaded worker pool for non-blocking tasks)
- **Hardware Serial Transport:** `serialport`

---

## Project Structure

```text
3d-scanner-studio/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── config/
│   └── default.toml
├── assets/
│   └── icons/
│       └── app_icon.svg
├── data/
│   ├── scans/
│   ├── pointclouds/
│   ├── models/
│   └── projects/
└── src/
    ├── main.rs                    # Config loading, tracing setup, eframe/wgpu startup
    ├── app.rs                     # ScannerStudioApp shell, frame update & event dispatch
    ├── core/
    │   ├── app_state.rs           # Compact shared AppState (active module, hardware, tasks, project)
    │   ├── config.rs              # TOML configuration loading, defaults, and saving
    │   ├── error.rs               # Structured AppError enum and user-friendly messages
    │   ├── events.rs              # AppEvent enum and FIFO EventBus
    │   ├── module_interface.rs    # AppModule trait, ModuleContext, ModuleDescriptor
    │   ├── module_registry.rs     # Deterministic module registry ready for plugin registration
    │   ├── navigation.rs          # Category definitions and built-in module IDs
    │   └── task_manager.rs        # Non-blocking Tokio TaskManager and TaskReporter
    ├── ui/
    │   ├── theme.rs               # Light engineering palette (#FFFFFF / #F8FAFC / #2563EB)
    │   ├── topbar.rs              # Top navigation bar (logo, workspace, project, settings)
    │   ├── sidebar.rs             # Collapsible categorized sidebar navigation
    │   ├── workspace.rs           # Central workspace canvas + notification banner
    │   ├── statusbar.rs           # Bottom status bar driven by shared AppState
    │   └── components/            # Reusable vector icons, headers, badges, empty states, viewports
    ├── modules/                   # Independent feature modules & placeholders
    ├── services/                  # Hardware, serial, camera, storage, and processing services
    └── utils/
```

---

## Architecture Overview

1. **Trait-Based Module System (`AppModule` + `ModuleRegistry`)**
   - Every view in the sidebar (and Settings) implements `AppModule` (`src/core/module_interface.rs`) and registers into `ModuleRegistry` (`src/core/module_registry.rs`) using a string identifier.
   - The core shell (`ScannerStudioApp`) does not hardcode individual feature implementations; it queries `ModuleRegistry` for navigation metadata and delegates rendering to the active module.
   - Future plugins or alternative algorithms (camera backends, laser detectors, reconstruction pipelines) can register new `AppModule` implementations without modifying the core shell.

2. **Decoupled Event Communication (`EventBus` + `AppEvent`)**
   - Modules publish `AppEvent` variants (`NavigateToModule`, `HardwareConnected`, `ScanStarted`, `TaskCompleted`, `SlicePositionChanged`, etc.) into `EventBus`.
   - `ScannerStudioApp` drains the bus each frame, updates centralized `AppState` where appropriate, and broadcasts events to all registered modules via `on_event`.

3. **Centralized vs. Module-Local State**
   - `AppState` (`src/core/app_state.rs`) stays compact: active module ID, hardware connection status, current project summary, active task count/progress, system status, and loaded `AppConfig`.
   - Module-specific state (such as Serial Monitor log history, Slice Studio axis/slider state, or Hardware Manager selected port) lives strictly inside each module.

4. **Non-Blocking Background Tasks (`TaskManager`)**
   - `TaskManager` (`src/core/task_manager.rs`) executes asynchronous work on a dedicated `tokio` runtime and streams progress/completion updates over an `mpsc` channel, calling `egui::Context::request_repaint()` so the UI remains responsive at all times.
   - You can test this immediately from **Overview** (`Run Simulated Job`) or **Batch Processing**.

5. **Offline-First Hardware Services**
   - `SerialService` (`src/services/serial_service.rs`) and `HardwareService` (`src/services/hardware_service.rs`) use `serialport::available_ports()` to discover real OS serial devices and never fake hardware connections.
   - All navigation items and UI workflows remain usable when no hardware is connected.

---

## Setup & Running

### Prerequisites

- **Rust toolchain** (stable `rustc` & `cargo`)
- On Windows: graphics drivers supporting `wgpu` (DirectX 12 / Vulkan).
- On Linux: standard graphics drivers (Vulkan/GL) and `libudev-dev` / `pkg-config` for `serialport`.

### Build & Verify

```bash
cd 3d-scanner-studio
cargo check
cargo test
```

### Launch the Desktop Application

```bash
cargo run
```

> **Windows (`x86_64-pc-windows-gnu` / MinGW) Note:** If your workspace path contains non-ASCII characters (for example `CĐ Vatly`), MinGW's `ld.exe` cannot resolve object files inside `target/`. A local `.cargo/config.toml` (ignored by `.gitignore`) configures an ASCII `target-dir` so `cargo check`, `cargo test`, and `cargo run` work directly. On other setups, you can remove `.cargo/config.toml` or override with `--target-dir`.

Configuration is loaded from `config/default.toml`. Set `RUST_LOG=debug` to inspect detailed structured `tracing` logs in the console.
