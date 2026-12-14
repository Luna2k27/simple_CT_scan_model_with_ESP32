$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$EngineDir = Join-Path $RepoRoot "python_engine"
$VenvPython = Join-Path $EngineDir ".venv\Scripts\python.exe"

if (-not (Test-Path $VenvPython)) {
    Write-Error "Virtual environment not found at $VenvPython. Run .\scripts\setup_python_env.ps1 first."
    exit 1
}

Write-Host "Validating isolated Python environment ($VenvPython)..."
& $VenvPython (Join-Path $EngineDir "setup_env.py") --validate

Write-Host ""
Write-Host "Checking COLMAP CLI..."
$Colmap = Get-Command colmap -ErrorAction SilentlyContinue
if ($Colmap) {
    Write-Host "COLMAP found: $($Colmap.Source)"
} else {
    Write-Warning "COLMAP CLI not found on PATH (required in Milestone 4 for photogrammetry)."
}
