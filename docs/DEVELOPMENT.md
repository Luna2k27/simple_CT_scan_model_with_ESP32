# Development Guide

## 1. Prerequisites

- **Rust:** Stable toolchain (`rustc 1.100.0` / `cargo 1.100.0` verified)
- **Python:** Python 3.11 recommended for CV binary wheels (`open3d`, `pycolmap`); Milestone 1 protocol worker also runs on Python 3.14.4 using stdlib only
- **OS:** Windows 10 / Windows 11 (x86_64)

---

## 2. Rust Setup & Commands

From `3d-scanner-studio/`:

```powershell
cargo check
cargo test
cargo run
```

To build a release binary:

```powershell
cargo build --release
```

### Windows GNU (`x86_64-pc-windows-gnu`) Non-ASCII Path Note

If the repository path contains non-ASCII characters (for example `CĐ Vatly`), MinGW's `ld.exe` cannot open object/response files inside `target/`. A gitignored `.cargo/config.toml` redirects `build.target-dir` to an ASCII temp directory (`C:/Users/vuthanhluan/AppData/Local/Temp/scanner-studio-target`) so `cargo check`, `cargo test`, and `cargo run` work directly without extra flags.

---

## 3. Python Virtual Environment Setup

Dependencies must stay isolated inside `python_engine/.venv/`. Never install project packages into the global Python environment.

Create and check the virtual environment:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\setup_python_env.ps1
powershell -ExecutionPolicy Bypass -File .\scripts\check_python_env.ps1
```

Activate manually in PowerShell:

```powershell
.\python_engine\.venv\Scripts\Activate.ps1
```

When ready to install CV packages (Milestones 2–4, Python 3.11 recommended):

```powershell
.\scripts\setup_python_env.ps1 -InstallDeps
```

Run Python worker protocol unit tests:

```powershell
.\python_engine\.venv\Scripts\python.exe -m unittest discover -s python_engine\tests -v
```

Run the Python worker standalone:

```powershell
.\scripts\run_python_engine.ps1
```
