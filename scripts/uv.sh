#!/usr/bin/env bash
# Contained uv wrapper: ALWAYS use this instead of calling `uv` directly.
# Keeps uv's cache and managed Python interpreters inside the repo (.uv/, git-ignored)
# and targets the tools/ project. Usage: scripts/uv.sh <uv args...>
#   scripts/uv.sh add pytest --dev
#   scripts/uv.sh run python tools/make_fixtures.py
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export UV_CACHE_DIR="$REPO_ROOT/.uv/cache"
export UV_PYTHON_INSTALL_DIR="$REPO_ROOT/.uv/python"
export UV_PYTHON_BIN_DIR="$REPO_ROOT/.uv/bin"
export UV_TOOL_DIR="$REPO_ROOT/.uv/tools"
export UV_PROJECT_ENVIRONMENT="$REPO_ROOT/tools/.venv"
exec uv --project "$REPO_ROOT/tools" "$@"
