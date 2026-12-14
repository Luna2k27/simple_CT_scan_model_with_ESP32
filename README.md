# 3D Scanner Studio

**3D Scanner Studio** is a modular desktop 3D scanning application built with a **hybrid Rust + Python architecture**. Rust (`egui`, `eframe`, `wgpu`, `tokio`) powers the responsive desktop UI shell, project management, 3D viewport, and process orchestration, while an isolated Python computer vision worker (`python_engine/.venv`) powers camera capture, image quality assessment, COLMAP photogrammetry, and Open3D mesh reconstruction over versioned JSON-Lines IPC.

> **Current Status:** **Milestone 1 (Foundation)** is implemented and verified. Camera capture (Milestone 2), multi-view image acquisition (Milestone 3), COLMAP/Open3D reconstruction (Milestone 4), interactive 3D rendering (Milestone 5), project archiving/export (Milestone 6), and PyInstaller release packaging (Milestone 7) are planned incrementally.

---

## Core Capabilities (Planned & Current)

- **Milestone 1 (Implemented):**
  - Persistent desktop workstation shell with collapsible **Sidebar**, **Topbar**, context-sensitive **Inspector Panel**, **Main Workspace**, and **Bottom Status Panel** (including recent logs drawer and error reporting).
  - Live **Light** and **Dark** themes (`src/ui/theme.rs`).
  - Decoupled 8-module navigation (`Workspace`, `Camera Studio`, `Scanner`, `3D Viewer`, `Project Manager`, `Export`, `Settings`, `About`) and domain subsystems (`camera`, `scanning`, `vision`, `reconstruction`, `rendering`, `storage`, `export`, `hardware`).
  - Isolated Python environment (`python_engine/.venv`) with versioned JSON-Lines IPC protocol (`v1.0`) and non-blocking Tokio handshake verification (`initialize_engine` → `shutdown`).
  - TOML configuration (`config/default.toml`), structured `tracing` logging, `thiserror` error reporting, and reusable confirmation/empty/loading/error UI components.
- **Upcoming Milestones (2–7):** See [docs/ROADMAP.md](docs/ROADMAP.md).

---

## Technology Stack

- **Desktop Application (Rust):** `eframe`, `egui`, `wgpu` (via `egui-wgpu`), `serde`, `serde_json`, `toml`, `tokio`, `tracing`, `tracing-subscriber`, `thiserror`, `anyhow`, `serialport`
- **Computer Vision Engine (Python):** Python (`python_engine/.venv`), with `OpenCV`, `NumPy`, `Open3D`, `pycolmap` / `COLMAP`, `Pillow`, `Pydantic`, and `PyYAML` planned for Milestones 2–4

---

## Quick Start

### 1. Build & Test Rust Application

```powershell
cd 3d-scanner-studio
cargo check
cargo test
cargo run
```

### 2. Set Up & Validate Python Environment

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\setup_python_env.ps1
powershell -ExecutionPolicy Bypass -File .\scripts\check_python_env.ps1
```

To activate the virtual environment manually in PowerShell:

```powershell
.\python_engine\.venv\Scripts\Activate.ps1
```

---

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — System layers, module interfaces, Rust↔Python JSON-Lines protocol, and data flow
- [Roadmap](docs/ROADMAP.md) — Milestones 1–7, completed vs. pending features, and known limitations
- [Development Guide](docs/DEVELOPMENT.md) — Rust & Python setup, running, testing, and Windows build notes
- [Changelog](CHANGELOG.md) — Versioned release history
