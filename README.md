# scry

Local, offline document OCR for images and PDFs. scry runs the PaddleOCR-VL-1.8 pipeline
(PP-DocLayoutV4 layout detection, then the PaddleOCR-VL 0.9B recognizer) in native Rust
(Candle). There is no Python, no ONNX Runtime and no network access at run time. It
returns Markdown, JSON or plain text, with tables as HTML, formulas as LaTeX and charts as
text.

```console
$ scry scan.png -o out/
scry 0.1.1 · CPU
  PP-DocLayoutV4 129c3f7 · PaddleOCR-VL-1.8 104b2c0
✓ scan.png · 1 page, 7 regions → out/scan.md · 1m 35s
```

## Install

Download the package for your platform, unpack it anywhere and run `scry` from that folder
or add it to `PATH`. Keep the bundled PDFium library next to the binary.

| Package | Platforms | GPU |
|---|---|---|
| `scry-<version>-<target>` | Windows x86_64, Linux x86_64 and aarch64, macOS arm64 | Metal on macOS; CPU elsewhere |
| `scry-cuda-<version>-<target>` | Windows and Linux x86_64 | NVIDIA, compute capability 8.0 or newer (Ampere and later) |

On Linux aarch64, scry needs an ARMv8.2-A CPU with FP16, for example AWS Graviton2 or
newer, Ampere Altra, or Raspberry Pi 5. Raspberry Pi 3 and 4 are not supported.

The CUDA package needs the NVIDIA driver and the CUDA 12 runtime (cuBLAS, cuRAND, NVRTC)
to be installed, and does not start without them. Use the plain package on machines without
an NVIDIA GPU. The plain package always works on the CPU.

### Build from source

Requires a stable Rust toolchain. The build downloads a pinned, checksum-verified PDFium
library into `.cache/native/` and places it next to the binary.

```bash
cargo build --release                 # CPU build (Metal included on macOS)
scripts/release.sh                    # packaged build in dist/ (scripts/release.ps1 on Windows)
```

The CUDA build needs the CUDA toolkit and a host compiler that its `nvcc` supports:

```bash
CUDA_COMPUTE_CAP=80 cargo build --release --features cuda
scripts/release.sh --cuda             # or: scripts/release.ps1 -Cuda
```

## Models

The model weights (about 2.1 GB) are downloaded once, separately. `scry models where`
prints the exact sources (Hugging Face repositories at pinned revisions) and destinations:

```
models/
  paddleocr-vl-1.8/     https://huggingface.co/PaddlePaddle/PaddleOCR-VL-1.8
  pp-doclayoutv4/       https://huggingface.co/PaddlePaddle/PP-DocLayoutV4_safetensors
```

For example, with the Hugging Face CLI (use the revisions that `scry models where` prints):

```bash
hf download PaddlePaddle/PaddleOCR-VL-1.8 --revision <rev> --local-dir models/paddleocr-vl-1.8
hf download PaddlePaddle/PP-DocLayoutV4_safetensors --revision <rev> --local-dir models/pp-doclayoutv4
scry models verify                    # checks sizes and sha256
```

scry looks for models in this order: `--models-dir <DIR>`, the `SCRY_MODELS_DIR`
environment variable, then `models/` next to the binary. Model licenses: see each model
card.

## Usage

```bash
scry scan.png                         # Markdown on stdout
scry report.pdf -o out/               # writes out/report.md
scry docs/ -o out/ --recursive        # every image and PDF under docs/
scry report.pdf --pages 1-3,7 --format json -o out/
scry book.pdf --ocr always            # OCR even pages that have a text layer
scry scan.png --save-figures -o out/  # also saves figure crops as PNG
```

Inputs are PNG, JPEG, WebP, BMP, TIFF (all pages) and PDF. PDF pages with a usable text
layer are read directly, which is very fast. Other pages are rendered and recognised.

| Option | Meaning |
|---|---|
| `--output <DIR>`, `-o` | Write `<DIR>/<input stem>.<ext>` instead of printing to stdout (required for several inputs) |
| `--format md\|json\|txt` | Markdown (default), JSON (schema in `docs/output-schema.md`) or plain text |
| `--device auto\|gpu\|cpu` | `auto` (default) uses a usable GPU, else the CPU; `gpu` fails (exit 5) without one. Also `SCRY_DEVICE` |
| `--pages <RANGES>` | 1-based pages, e.g. `1-3,7,10-` |
| `--dpi <N>` | Rendering resolution for PDF pages (default 200) |
| `--ocr auto\|always\|never` | For PDF pages with a text layer: OCR only if it is unusable (default), always, or never |
| `--recursive` | Search directories recursively |
| `--save-figures` | Save figure crops next to the output (needs `--output`) |
| `--layout-threshold <F>` | Layout score threshold in 0..=1 (default 0.3) |
| `--models-dir <DIR>` | Model directory |
| `--progress auto\|rich\|plain\|json` | Progress display on stderr: rich on a terminal, plain lines otherwise, or JSON lines for scripts |
| `--no-color` | No colours (`NO_COLOR` is honoured too) |
| `--quiet`, `-q` | Only print errors |
| `--verbose`, `-v` | More diagnostics on stderr (`-vv` for even more) |
| `--help`, `-h` / `--version`, `-V` | Help and version |

stdout carries only document output; progress, logs and errors go to stderr. So
`scry scan.png > scan.md` works with progress still visible.

### Exit codes

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Runtime failure |
| `2` | Usage error |
| `3` | Partial failure: some inputs failed, the others were written |
| `4` | Missing models or native libraries |
| `5` | GPU requested (`--device gpu`) but none is usable |

## Troubleshooting

- **Check the setup** with `scry doctor`. It lists the devices, the PDFium library and every
  model file, and says what is missing.
- **"model … not found":** run `scry models where` and download the files it lists, then
  `scry models verify`.
- **"PDFium: not found":** the library that ships with scry (`pdfium.dll`, `libpdfium.so`
  or `libpdfium.dylib`) must stay next to the binary. Unpack the whole package again.
- **The GPU is not used:** `scry doctor` shows why. CUDA needs the `scry-cuda` package and
  an NVIDIA GPU with compute capability 8.0 or newer; older GPUs (for example the GTX 10
  series) use the CPU. On macOS, Metal is used automatically.
- **The CUDA package does not start:** install the NVIDIA driver and the CUDA 12 runtime, or
  use the plain package.
- **Slow on the CPU:** recognition of a scanned page takes one to a few minutes on a laptop
  CPU (see `docs/BENCHMARKS.md`). PDFs with a text layer take milliseconds. Use `--pages`
  to parse only what you need.
- **Garbled output in a pipe or log:** use `--progress plain` or `--no-color`. For scripts,
  `--progress json` writes one JSON event per line.

## Development

See `AGENTS.md` (workflow and rules), `docs/SPEC.md`, `docs/TASKS.md` and
`docs/DECISIONS.md`. The verification gate is `scripts/check.sh` (or `scripts/check.ps1`).
Set `SCRY_MODEL_TESTS=1` to include the model tests and `SCRY_GPU_TESTS=1` for the GPU
step. Development happens on the `dev` branch, and `main` holds releases. CI
(`.github/workflows/ci.yml`) runs the gate on every platform for each push and pull request,
and builds release packages only for `main`, `v*` tags and manual runs.

## License

scry is released under the MIT License: see `LICENSE`. Copyright (c) 2026 Mohammad Ishrak
Abedin. Third-party notices (PDFium, Rust crates, model weights) are in each package's
`LICENSES/` folder.
