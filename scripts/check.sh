#!/usr/bin/env bash
# Full verification gate (AGENTS.md §4). Run from anywhere; exits non-zero on the first failure.
# Set SCRY_MODEL_TESTS=1 to also run the gated model tests (needs weights in models/).
# Set SCRY_GPU_TESTS=1 to also lint and run the GPU tests with SCRY_GPU_FEATURES (default
# `cuda` off macOS; needs the CUDA toolkit and a supported host compiler; D-40).
# Mirrors scripts/check.ps1.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

step() { printf '\n==> %s\n' "$*"; "$@"; }

step cargo fmt --all -- --check
# Default features (the CPU build; Metal on macOS). GPU features are a separate step (D-40).
step cargo clippy --all-targets -- -D warnings
step cargo test --all-targets
if [[ "${SCRY_MODEL_TESTS:-}" == "1" ]]; then
  step cargo test --release -- --ignored
fi
if [[ "${SCRY_GPU_TESTS:-}" == "1" ]]; then
  if [[ "$(uname -s)" == "Darwin" ]]; then default_gpu=""; else default_gpu="cuda"; fi
  gpu_features="${SCRY_GPU_FEATURES-$default_gpu}"
  step cargo clippy --all-targets --features "$gpu_features" --target-dir target/gpu -- -D warnings
  step cargo test --release --features "$gpu_features" --target-dir target/gpu --test gpu -- --ignored
fi
if [[ -d tools/tests ]]; then
  step scripts/uv.sh run pytest tools/tests
fi
printf '\n==> gate passed\n'
