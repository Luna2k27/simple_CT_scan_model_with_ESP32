"""Environment bootstrap and dependency validation utility for python_engine."""

from __future__ import annotations

import argparse
import importlib
import json
import os
import shutil
import subprocess
import sys
import venv
from pathlib import Path

ENGINE_ROOT = Path(__file__).resolve().parent
VENV_DIR = ENGINE_ROOT / ".venv"


def venv_python_path() -> Path:
    if os.name == "nt":
        return VENV_DIR / "Scripts" / "python.exe"
    return VENV_DIR / "bin" / "python"


def create_venv() -> Path:
    py_path = venv_python_path()
    if py_path.exists():
        return py_path
    builder = venv.EnvBuilder(with_pip=True, clear=False)
    builder.create(VENV_DIR)
    return py_path


def check_dependency(module_name: str) -> dict[str, object]:
    try:
        mod = importlib.import_module(module_name)
        version = getattr(mod, "__version__", "unknown")
        return {"available": True, "version": str(version)}
    except Exception as exc:  # noqa: BLE001
        return {"available": False, "error": str(exc)}


def validate_environment() -> dict[str, object]:
    colmap_bin = shutil.which("colmap")
    return {
        "python_version": sys.version.split()[0],
        "executable": sys.executable,
        "in_venv": sys.prefix != sys.base_prefix,
        "dependencies": {
            "cv2": check_dependency("cv2"),
            "numpy": check_dependency("numpy"),
            "open3d": check_dependency("open3d"),
            "pycolmap": check_dependency("pycolmap"),
            "PIL": check_dependency("PIL"),
            "pydantic": check_dependency("pydantic"),
            "yaml": check_dependency("yaml"),
        },
        "colmap_cli": {
            "available": colmap_bin is not None,
            "path": colmap_bin,
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Setup and validate 3D Scanner Studio Python engine")
    parser.add_argument("--create-venv", action="store_true", help="Create python_engine/.venv if missing")
    parser.add_argument("--install", action="store_true", help="Install requirements.txt into .venv")
    parser.add_argument("--validate", action="store_true", help="Print JSON environment validation report")
    args = parser.parse_args()

    if args.create_venv:
        py_path = create_venv()
        print(f"Virtual environment ready: {py_path}")

    if args.install:
        py_path = create_venv()
        req = ENGINE_ROOT / "requirements.txt"
        subprocess.check_call([str(py_path), "-m", "pip", "install", "-r", str(req)])

    if args.validate or (not args.create_venv and not args.install):
        report = validate_environment()
        print(json.dumps(report, indent=2))

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
