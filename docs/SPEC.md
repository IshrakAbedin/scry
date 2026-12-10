# scry — Specification

Status: **draft v0.1**. Changes need the user's approval and an entry in `DECISIONS.md`.

## 1. Goal

`scry` is a single command-line tool that turns images and PDFs into structured text
(Markdown, JSON, plain text) **fully offline**, using the PaddleOCR-VL-1.6 document-parsing
pipeline. It picks the GPU automatically when available, falls back to the CPU, and shows a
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
             └─ layout (PP-DocLayoutV3, ONNX Runtime)
                  → regions {class, bbox/polygon, score, reading_order}
                  └─ recognize (PaddleOCR-VL-1.6 0.9B) per region,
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

- Model: PP-DocLayoutV3 exported to ONNX (`tools/export_layout_onnx.py`), 800×800 input,
  25 classes, with model-supplied reading order.
- Runtime: the `ort` crate. ONNX Runtime is either statically linked or bundled
  automatically by the build (§8); it is never a user install. Execution providers are
  tried in the order the device selection gives (§3).
- Postprocessing: score threshold (`--layout-threshold`, default taken from the reference
  config), NMS where needed, mapping boxes back to page coordinates, then reading order.
- **Reference parity:** for the fixture pages, the boxes must match the Python reference
  (`tools/reference_layout.py`) within a tolerance of IoU ≥ 0.95 per matched box, with the
  same class.

### 2.3 Recognition

- Model: PaddleOCR-VL-1.6 (0.9B, NaViT encoder + ERNIE-4.5-0.3B decoder), safetensors.
- Backend (first choice): the `oar-ocr-vl` crate (Candle). It sits behind
  `trait Recognizer`, so a llama.cpp/GGUF backend can be added later without touching the
  pipeline.
- Task prompts by region class: text → OCR, table → Table, formula → Formula, chart → Chart.
  Image/figure regions are not recognized by default. They are emitted as figure
  placeholders with bounding boxes, and can optionally be saved as crops (`--save-figures`).
- Decoding is greedy (temperature 0) so output is deterministic.
- Spike S3 must confirm that 1.6 weights load in the chosen backend. The 1.6 architecture is
  identical to 1.5.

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

  | Platform | Layout (ORT EP) | Recognizer (Candle) |
  |---|---|---|
  | Linux x86_64/aarch64 | CUDA | CUDA |
  | Windows x86_64 | CUDA (DirectML as a candidate, evaluated in S2) | CUDA |
  | macOS arm64 | CoreML | Metal |

- `auto`: probe the platform's accelerators (driver/runtime present, EP and Candle device
  initialize). If they work, use them; otherwise use the CPU and note it once in the UI.
- `gpu`: if the GPU is not usable, **fail** with an actionable message. Do not fall back
  silently.
- `cpu`: never touch the GPU.
- Layout and recognition may end up on different devices; for example, ORT CUDA works but
  Candle CUDA does not. The UI and the JSON metadata report each stage's device separately.
- Selection logic is a pure function of (requested device, probe results). It is fully
  unit-tested with fake probes.
- Build: one release package per platform. On Linux and Windows, it is built with CUDA
  support and must still **run on machines with no NVIDIA driver or CUDA** (CUDA loaded
  dynamically; CPU fallback). Spike S4 verifies this. If it turns out to be impossible,
  ship two packages (`scry` and `scry-cpu`) and record the decision.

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
  not found at models/pp-doclayoutv3.onnx. Run `scry models where` for download
  instructions."
- `scry doctor` prints a checklist: CUDA driver, ORT library and its EPs, Candle CUDA,
  PDFium, and each model file (present, sha256 OK).
- The UI is driven **only** by `ProgressEvent`s from the core library. Every renderer is
  snapshot-tested with `insta` against scripted event sequences.

Candidate crates, decided during M6: `indicatif`, `console`, `comfy-table`, and optionally
`ratatui` in inline-viewport mode.

## 6. Quality targets (v1)

- Correctness: on the fixture set, the Markdown output matches the Python reference
  pipeline (normalised edit distance ≤ 0.02 per page). These are model tests.
- Robustness: no panics on any fixture, including corrupt and empty files (fuzz-style tests
  on ingest).
- Performance (measured, not gated): record pages per second on CPU and GPU in
  `docs/BENCHMARKS.md`.
- Startup: `scry --help` returns in under 100 ms (no models loaded).

## 7. Model files (downloaded by the user, never by the agent)

| Artefact | Expected path | Notes |
|---|---|---|
| PaddleOCR-VL-1.6 weights (safetensors + tokenizer + config) | `models/paddleocr-vl-1.6/` | HF `PaddlePaddle/PaddleOCR-VL-1.6` |
| PP-DocLayoutV3 source weights | `models/pp-doclayoutv3-src/` | HF `PaddlePaddle/PP-DocLayoutV3_safetensors`; input for the ONNX export |
| PP-DocLayoutV3 ONNX (generated) | `models/pp-doclayoutv3.onnx` | Produced by `tools/export_layout_onnx.py` |

Exact files, sizes and checksums are recorded in `models/manifest.toml` once they are known.

## 8. Platforms and native libraries

- **Targets:** Windows x86_64 (MSVC), Linux x86_64 and aarch64 (glibc), macOS arm64.
- **ONNX Runtime:** statically linked where possible (`ort` `download-binaries`, the
  default, which uses pyke static builds). Where an execution provider needs shared
  libraries (CUDA/TensorRT), they are fetched by the build, copied next to the binary
  (`copy-dylibs`), and **shipped in the release package**. Users never install ONNX Runtime
  or set `ORT_DYLIB_PATH`. The build cache is `.cache/ort/`, set through
  `.cargo/config.toml`.
- **PDFium:** statically linked if feasible. Otherwise a pinned prebuilt library is fetched
  by `build.rs` (with a sha256 check) and bundled next to the binary. Spike S1 decides.
- **Not bundled:** the GPU driver and the CUDA/cuDNN runtime. Their absence means CPU
  fallback, and `scry doctor` explains it.
- **Release package layout:** `scry[.exe]` + bundled shared libraries (if any) +
  `LICENSES/` (third-party notices for ONNX Runtime, PDFium, etc.) + `models/README.md`.
  Models are not included.
