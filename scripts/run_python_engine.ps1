$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$EngineDir = Join-Path $RepoRoot "python_engine"
$VenvPython = Join-Path $EngineDir ".venv\Scripts\python.exe"
$SrcDir = Join-Path $EngineDir "src"

if (-not (Test-Path $VenvPython)) {
    Write-Error "Virtual environment not found at $VenvPython. Run .\scripts\setup_python_env.ps1 first."
    exit 1
}

$env:PYTHONPATH = $SrcDir
& $VenvPython -m scanner_engine.worker
