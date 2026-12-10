# Contained uv wrapper for Windows: ALWAYS use this instead of calling `uv` directly.
# Mirrors scripts/uv.sh. Usage: .\scripts\uv.ps1 <uv args...>
$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$env:UV_CACHE_DIR = Join-Path $RepoRoot ".uv/cache"
$env:UV_PYTHON_INSTALL_DIR = Join-Path $RepoRoot ".uv/python"
$env:UV_PYTHON_BIN_DIR = Join-Path $RepoRoot ".uv/bin"
$env:UV_TOOL_DIR = Join-Path $RepoRoot ".uv/tools"
$env:UV_PROJECT_ENVIRONMENT = Join-Path $RepoRoot "tools/.venv"
& uv --project (Join-Path $RepoRoot "tools") @args
exit $LASTEXITCODE
