# scry — Specification

Status: **v0.3**. Changes need the user's approval and an entry in `DECISIONS.md`.
- v0.2: native Rust models, PaddleOCR-VL-1.8 + PP-DocLayoutV4 (D-9).
- v0.3: matches the v1 implementation (T8.3, D-44). There is a separate CUDA package
  (D-40), and the UI crates are decided (D-34, D-38).

## 1. Goal

`scry` is a single command-line tool that turns images and PDFs into structured text
(Markdown, JSON, plain text) **fully offline**, using the PaddleOCR-VL-1.8 document-parsing
pipeline (PP-DocLayoutV4 layout + PaddleOCR-VL-1.8 recognizer). It picks the GPU automatically when available, falls back to the CPU, and shows a
clear, attractive terminal UI while it works.

### Non-goals (v1)

- Interactive input. The UI displays output only; there is no prompt or REPL.
- Office formats (docx/pptx/xlsx). This may be revisited after v1.
- Training or fine-tuning.
- A network server or API. This may be revisited after v1.
- Bundling model weights inside the executable.

## 2. Pipeline

```
input file(s)
  └─ ingest ──► pages (RGB images, plus an optional native text layer)
        └─ for each page:
             ├─ text layer present & --ocr=auto → emit native text (skip models)
             └─ layout (PP-DocLayoutV4, Candle)
                  → regions {class, bbox/polygon, score, reading_order}
                  └─ recognize (PaddleOCR-VL-1.8 0.9B, Candle) per region,
                     with a task prompt by class: text | table | formula | chart
                  └─ assemble → Page { regions with content }
  └─ output writers (md | json | txt) ──► files / stdout
```

### 2.1 Ingest

- **Images:** PNG, JPEG, WebP, BMP, and TIFF (including multi-page TIFF). Apply EXIF
  orientation before anything else.
- **PDF:** render through PDFium (`pdfium-render`, with the library loaded dynamically).
  The default DPI is 200 (`--dpi`). For each page, detect whether a usable native text layer
  exists. The heuristic: extractable text over a threshold character count, and no
  page-covering image. Record the heuristic in `DECISIONS.md`.
- **Page selection:** `--pages 1-3,7,10-` (1-based, inclusive, open-ended ranges allowed).
- **Directories:** with `--recursive`, find the supported files inside them.
- **Unsupported or corrupt input:** report a per-file error and continue with the other
  files. The exit code reflects partial failure (§4).

### 2.2 Layout

- Model: PP-DocLayoutV4 (safetensors, `PaddlePaddle/PP-DocLayoutV4_safetensors`), with
  model-supplied reading order. V4 can also predict page deformation; rectifying crops of
  photographed or skewed pages with it is not part of v1.
- Runtime: native Rust through `oar-ocr-vl` (`PpDocLayoutV4`, Candle), on the same device
  as the recognizer (§3). No ONNX Runtime and no ONNX export step (D-9).
- It sits behind `trait LayoutDetector`, so another backend can be swapped in later.
- Postprocessing: score threshold (`--layout-threshold`, default taken from the reference
  config), NMS where needed, mapping boxes back to page coordinates, then reading order.
- **Reference parity:** for the fixture pages, the boxes must match the Python reference
  (`tools/reference_layout.py`, which runs the official Python model) within a tolerance of IoU ≥ 0.95 per matched box, with the
  same class.

### 2.3 Recognition

- Model: PaddleOCR-VL-1.8 (0.9B, NaViT encoder + ERNIE-4.5-0.3B decoder), safetensors.
  1.8 keeps the 1.5/1.6 architecture with new weights.
- Backend (first choice): the `oar-ocr-vl` crate (Candle). It sits behind
  `trait Recognizer`, so a llama.cpp/GGUF backend can be added later without touching the
  pipeline.
- Task prompts by region class: text → OCR, table → Table, formula → Formula, chart → Chart.
  Image/figure regions are not recognized by default. They are emitted as figure
  placeholders with bounding boxes, and can optionally be saved as crops (`--save-figures`).
- Decoding is greedy (temperature 0) so output is deterministic.
- Spike S3 must confirm that 1.8 weights load in the chosen backend and match the Python
  reference.

### 2.4 Output

| Format | Flag | Content |
|---|---|---|
| Markdown | `--format md` (default) | Regions in reading order; tables as Markdown (or HTML when they have merged cells); formulas as `$$…$$`; figures as placeholders |
| JSON | `--format json` | Full structure: document → pages → regions {id, class, bbox, polygon?, score, order, content, source: "ocr" or "native"} plus run metadata (model versions, device, timings) |
| Text | `--format txt` | Plain text in reading order |

- Output goes to stdout when there is a single input and no `-o`. Otherwise each input
  becomes `<out_dir>/<input_stem>.<ext>`.
- A versioned JSON schema (`schema_version`) is documented in `docs/output-schema.md`.

## 3. Device selection

- Flag `--device auto|gpu|cpu`. The default is `auto`. Env var `SCRY_DEVICE` overrides the
  default; the flag overrides the env var.
- "GPU" means the best accelerator available on the platform:

  | Platform | Layout + recognizer (Candle) |
  |---|---|
  | Linux x86_64/aarch64 | CUDA |
  | Windows x86_64 | CUDA |
  | macOS arm64 | Metal |

  Both stages run on Candle, so there is one device per run. Non-NVIDIA GPUs on Windows and
  Linux (AMD, Intel) use the CPU. That was already true for the recognizer in v0.1; only the
  layout stage loses the DirectML candidate (D-9).
- **NVIDIA GPUs need compute capability ≥ 8.0** (Ampere / RTX 30-series or newer), because
  `oar-ocr-vl`'s CUDA kernels and flash-attention require it. Older NVIDIA GPUs count as
  "no usable GPU": `auto` uses the CPU, `gpu` fails with a message naming the GPU and the
  requirement, and `scry doctor` explains it (D-12).

- `auto`: probe the platform's accelerators (driver/runtime present, Candle device
  initializes). If they work, use them; otherwise use the CPU and note it once in the UI.
- `gpu`: if the GPU is not usable, **fail** with an actionable message. Do not fall back
  silently.
- `cpu`: never touch the GPU.
- The UI and the JSON metadata report the device of each stage (layout and recognition)
  separately, so per-stage placement can be added later without a schema change.
- Selection logic is a pure function of (requested device, probe results). It is fully
  unit-tested with fake probes.
- Build: **two packages** (D-40). Candle links the CUDA libraries at load time, so a CUDA
  binary cannot start without the NVIDIA driver and CUDA runtime.
  - `scry`: the default build. It uses the CPU, plus Metal on macOS, and runs on every
    machine.
  - `scry-cuda`: Windows and Linux x86_64, built with `--features cuda` and
    `CUDA_COMPUTE_CAP` ≥ 80. It needs the NVIDIA driver and the CUDA 12 runtime.
  The probes use the CUDA driver API (device name and compute capability) and Candle's
  Metal device.

## 4. CLI contract

```
scry [OPTIONS] <INPUT>...            # main command: parse documents
scry doctor                          # environment report (devices, libraries, models)
scry models [list|verify|where]      # model files: expected paths, sha256 check
```

Main options: `-o/--output <DIR>`, `--format md|json|txt`, `--device auto|gpu|cpu`,
`--pages <RANGES>`, `--dpi <N>`, `--ocr auto|always|never` (for PDFs with a text layer),
`--recursive`, `--save-figures`, `--models-dir <DIR>`, `--layout-threshold <F>`,
`--progress auto|rich|plain|json`, `--no-color`, `-q/--quiet`, `-v/--verbose` (repeatable),
`--version`, `--help`.

Exit codes: `0` success; `1` runtime failure; `2` usage error; `3` partial failure (some
inputs failed); `4` missing models or libraries; `5` GPU requested but unavailable.

stdout carries document output only. All UI and logs go to stderr.

## 5. Terminal UI

Inspired by the Claude Code CLI: calm and informative, never noisy.

- **Rich mode** (stderr is a TTY): a header line with the tool version, the device for each
  stage, and the model versions. Then, for each file, a status line with a spinner and a
  nested tree of steps (`⎿ rendering page 3/12`, `⎿ layout: 14 regions`,
  `⎿ recognizing 9/14`). Each step ends with ✓ or ✗ and its elapsed time. Progress bars
  show page and region progress. The run ends with a summary table: files, pages, regions,
  time, pages per second, and output paths.
- **Plain mode** (not a TTY, or `--progress plain`): one line per event, no ANSI codes.
  This works in CI and with pipes.
- **JSON-lines mode** (`--progress json`): one JSON event per line on stderr, for scripting.
- Respect `NO_COLOR` and `--no-color`. Degrade gracefully on narrow terminals (under 60
  columns: drop the tree and keep the status lines).
- Errors are shown in a short boxed message with a one-line hint, for example: "Layout model
  not found at models/pp-doclayoutv4/. Run `scry models where` for download
  instructions."
- `scry doctor` prints a checklist: CUDA driver, Candle CUDA/Metal,
  PDFium, and each model file (present, sha256 OK).
- The UI is driven **only** by `ProgressEvent`s from the core library. Every renderer is
  snapshot-tested with `insta` against scripted event sequences.

Crates (decided in M6): `console` for terminal facts, colour and width. The renderers, the
summary table and the error boxes are hand-written on top of it (D-34, D-38). The
`doctor` and `models` reports use the same plain/rich rules on stdout (D-39). `-v` switches
rich progress to plain lines, so that log lines do not tear the live area (D-44).

## 6. Quality targets (v1)

- Correctness: on the fixture set, the Markdown output matches the Python reference
  pipeline (normalised edit distance ≤ 0.02 per page). These are model tests.
- Robustness: no panics on any fixture, including corrupt and empty files (fuzz-style tests
  on ingest).
- Performance (measured, not gated): record pages per second on CPU and GPU in
  `docs/BENCHMARKS.md`.
- Startup: `scry --help` returns in under 100 ms (no models loaded). Measured: about 12 ms
  for the packaged Windows binary.

## 7. Model files (downloaded by the user, never by the agent)

| Artefact | Expected path | Notes |
|---|---|---|
| PaddleOCR-VL-1.8 weights (safetensors + tokenizer + config) | `models/paddleocr-vl-1.8/` | HF `PaddlePaddle/PaddleOCR-VL-1.8` (pinned revision in the manifest) |
| PP-DocLayoutV4 weights (safetensors + config) | `models/pp-doclayoutv4/` | HF `PaddlePaddle/PP-DocLayoutV4_safetensors` (pinned revision in the manifest) |

Exact files, sizes and checksums are recorded in `models/manifest.toml` once they are known.

## 8. Platforms and native libraries

- **Targets:** Windows x86_64 (MSVC), Linux x86_64 and aarch64 (glibc), macOS arm64.
- **Models run in native Rust** (Candle, through `oar-ocr-vl`). There is no ONNX Runtime.
  Metal is enabled for every macOS build. CUDA is the opt-in `cuda` feature, built as a
  separate package (§3, D-40).
- **PDFium:** a pinned prebuilt shared library fetched by `build.rs` (sha256-checked) and
  bundled next to the binary (D-8).
- **Not bundled:** the GPU driver and the CUDA/cuDNN runtime. Their absence means CPU
  fallback, and `scry doctor` explains it.
- **Release package layout** (`scripts/release.{sh,ps1}`, D-42): `scry[.exe]` + the
  bundled PDFium library + `LICENSE` (MIT) + `LICENSES/` (PDFium license, generated list of third-party
  crates, model notice) + `models/README.md` + `README.md`. Models are not included. Each
  package is smoke-tested from a fresh folder. CI builds it on every target
  (`.github/workflows/ci.yml`, D-43).
