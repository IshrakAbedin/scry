#!/usr/bin/env bash
# Build and package a scry release for this machine (T8.1; DECISIONS.md D-42).
# Mirrors scripts/release.ps1.
#
#   scripts/release.sh [--cuda] [--skip-smoke]
#
# Builds with the `dist` profile (LTO, stripped) and assembles
#   dist/scry[-cuda]-<version>-<target>/
#     scry[.exe]  bundled PDFium library  LICENSE  LICENSES/  models/README.md  README.md
# plus a .tar.gz of it. Then copies the package to a fresh temporary folder (with spaces and
# non-ASCII characters in its path) and checks that the copy runs: `--version`, `doctor`
# (exit 4 without models, PDFium found) and a text-layer PDF.
#
# --cuda builds the separate CUDA binary (D-40). It needs the CUDA toolkit, an nvcc-supported
# host compiler, and CUDA_COMPUTE_CAP (default 80). The smoke test then also needs the
# NVIDIA driver and CUDA runtime on this machine.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

cuda=0
smoke=1
for arg in "$@"; do
  case "$arg" in
    --cuda) cuda=1 ;;
    --skip-smoke) smoke=0 ;;
    *) echo "usage: scripts/release.sh [--cuda] [--skip-smoke]" >&2; exit 2 ;;
  esac
done

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
target="$(rustc -vV | sed -n 's/^host: //p')"
name="scry"
features=()
if [[ $cuda == 1 ]]; then
  name="scry-cuda"
  features=(--features cuda)
  export CUDA_COMPUTE_CAP="${CUDA_COMPUTE_CAP:-80}"
fi
exe="scry"
case "$target" in *windows*) exe="scry.exe" ;; esac
pkg="dist/$name-$version-$target"

echo "==> cargo build --profile dist ${features[*]+"${features[*]}"}"
cargo build --locked --profile dist ${features[@]+"${features[@]}"}

echo "==> assembling $pkg"
rm -rf "$pkg"
mkdir -p "$pkg/LICENSES" "$pkg/models"
cp "target/dist/$exe" "$pkg/"
lib=""
for candidate in pdfium.dll libpdfium.so libpdfium.dylib; do
  if [[ -f "target/dist/$candidate" ]]; then lib="$candidate"; fi
done
if [[ -z "$lib" ]]; then
  echo "error: no PDFium library in target/dist (see build.rs)" >&2
  exit 1
fi
cp "target/dist/$lib" "$pkg/"
pdfium_license="$(find .cache/native/pdfium -name "$lib" -print -quit | xargs dirname)/LICENSE"
cp "$pdfium_license" "$pkg/LICENSES/PDFium-LICENSE"
scripts/uv.sh run python tools/third_party.py "$pkg/LICENSES/THIRD-PARTY-CRATES.md" \
  --filter-platform "$target" ${features[@]+"${features[@]}"}
cp packaging/MODELS-NOTICE.md "$pkg/LICENSES/MODELS.md"
cp models/README.md "$pkg/models/README.md"
cp LICENSE "$pkg/LICENSE"
if [[ -f README.md ]]; then cp README.md "$pkg/README.md"; fi
tar -czf "$pkg.tar.gz" -C dist "$(basename "$pkg")"
echo "    $pkg.tar.gz"

if [[ $smoke == 1 ]]; then
  echo "==> smoke test of the packaged binary"
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  home="$tmp/scry tëst"
  mkdir -p "$home/no models"
  cp -R "$pkg" "$home/pkg"
  cp tests/fixtures/text-3page.pdf "$home/ünï cödé.pdf"
  bin="$home/pkg/$exe"
  "$bin" --version | grep -q "scry $version"
  set +e
  doctor="$(SCRY_MODELS_DIR="$home/no models" "$bin" doctor)"
  status=$?
  set -e
  [[ $status == 4 ]] || { echo "doctor exited $status, expected 4 (models missing)" >&2; exit 1; }
  grep -q "ok       PDFium" <<<"$doctor" || { echo "doctor did not find the bundled PDFium" >&2; echo "$doctor" >&2; exit 1; }
  out="$(SCRY_MODELS_DIR="$home/no models" "$bin" "$home/ünï cödé.pdf" --progress plain)"
  [[ -n "$out" ]] || { echo "no output for the text-layer PDF" >&2; exit 1; }
  echo "    --version, doctor and a text-layer PDF work from $home/pkg"
fi
echo "==> release package done"
