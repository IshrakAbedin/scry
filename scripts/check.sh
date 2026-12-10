#!/usr/bin/env bash
# Full verification gate (AGENTS.md §4). Run from anywhere; exits non-zero on the first failure.
# Set SCRY_MODEL_TESTS=1 to also run the gated model tests (needs weights in models/).
# Mirrors scripts/check.ps1.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

step() { printf '\n==> %s\n' "$*"; "$@"; }

step cargo fmt --all -- --check
step cargo clippy --all-targets --all-features -- -D warnings
step cargo test --all-targets
if [[ "${SCRY_MODEL_TESTS:-}" == "1" ]]; then
  step cargo test --release -- --ignored
fi
if [[ -d tools/tests ]]; then
  step scripts/uv.sh run pytest tools/tests
fi
printf '\n==> gate passed\n'
