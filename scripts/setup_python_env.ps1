param(
    [switch]$InstallDeps,
    [string]$PythonCmd = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$EngineDir = Join-Path $RepoRoot "python_engine"
$VenvDir = Join-Path $EngineDir ".venv"
$VenvPython = Join-Path $VenvDir "Scripts\python.exe"
$Requirements = Join-Path $EngineDir "requirements.txt"

Write-Host "[1/4] Checking Python availability..."
if ([string]::IsNullOrWhiteSpace($PythonCmd)) {
    if (Get-Command python -ErrorAction SilentlyContinue) {
        $PythonCmd = "python"
    } elseif (Get-Command python3 -ErrorAction SilentlyContinue) {
        $PythonCmd = "python3"
    } else {
        throw "Python was not found on PATH. Install Python 3.11 (recommended) and retry."
    }
}

& $PythonCmd --version

Write-Host "[2/4] Ensuring virtual environment at $VenvDir..."
if (-not (Test-Path $VenvPython)) {
    & $PythonCmd -m venv $VenvDir
}

Write-Host "[3/4] Activating virtual environment..."
$ActivateScript = Join-Path $VenvDir "Scripts\Activate.ps1"
if (Test-Path $ActivateScript) {
    . $ActivateScript
}

& $VenvPython --version

if ($InstallDeps) {
    Write-Host "[4/4] Installing dependencies from requirements.txt into .venv..."
    & $VenvPython -m pip install --upgrade pip
    & $VenvPython -m pip install -r $Requirements
} else {
    Write-Host "[4/4] Skipping pip install (pass -InstallDeps when ready for Milestone 2-4 CV packages)."
}

& $VenvPython (Join-Path $EngineDir "setup_env.py") --validate
