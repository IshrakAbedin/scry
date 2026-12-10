# Task board

**This file is the source of truth for progress.** Update it in the same commit as the work.

Status values: `todo` · `doing` · `done` · `blocked: <reason>` · `dropped: <reason>`
Rules: one `doing` at a time. Every task is built with TDD (AGENTS.md §3) and committed
after the verification gate (AGENTS.md §4) passes.

Legend: **AC** = acceptance criteria · **Dep** = dependencies · 🔽 = needs a user download

---

## M0 — Bootstrap

| ID | Task | Dep | Status |
|---|---|---|---|
| T0.1 | Confirm the project/binary name with the user (placeholder `pocr`); rename in docs if it changes | – | done |
| T0.2 | `git init`; check that `.gitignore` is present and correct; initial commit of the bootstrap docs | T0.1 | done |
| T0.3 | Check that `.cargo/config.toml` exists (sets `ORT_CACHE_DIR` to the repo-local `.cache/ort`); `cargo init --name <name>` (binary crate, edition 2024); split into `lib.rs` + thin `main.rs`; add `[lints]` (clippy `-D warnings` policy); add a smoke test asserting that `--version` works (via `assert_cmd`, added with `cargo add --dev`) | T0.2 | done |
| T0.4 | `scripts/uv.sh init --bare` (creates `tools/pyproject.toml`); `scripts/uv.sh python pin 3.12`; confirm that `scripts/uv.sh cache dir` and `scripts/uv.sh python dir` print paths **inside the repo**; `scripts/uv.sh add --dev pytest`; add a trivial passing `tools/tests/test_smoke.py`; check that `tools/.venv` and `.uv/` are ignored by git; commit `pyproject.toml` + `uv.lock` + `.python-version` | T0.2 | done |
| T0.5 | Add `scripts/check.sh` **and** `scripts/check.ps1` to run the full verification gate (§4); confirm that each exits non-zero when any step fails | T0.3, T0.4 | done |

**AC for M0:** clean clone, then `scripts/check.sh` passes; `git status` is clean; nothing
has been written outside the repo, apart from the cargo registry cache.

## M1 — Spikes (de-risk). Each spike ends with a go/no-go entry in DECISIONS.md

| ID | Task | Dep | Status |
|---|---|---|---|
| S1 | **PDFium:** add `pdfium-render`; choose static linking, or a pinned prebuilt library fetched by `build.rs` (sha256-checked, cached in `.cache/native/`, copied next to the binary), and verify the choice on each target where possible; render page 1 of a generated fixture PDF to RGB; extract its text layer. Gated test. Fixture PDF made by `tools/make_fixtures.py` | M0 | done |
| S2 🔽 | **Layout (native):** load PP-DocLayoutV4 from `models/pp-doclayoutv4/` with `oar-ocr-vl` (`PpDocLayoutV4`, Candle) on CPU; run it on fixture pages. `tools/reference_layout.py` runs the official Python model and dumps reference boxes as JSON; Rust output matches it (IoU ≥ 0.95, same class, same reading order). Check `oar-ocr-vl` for conflicts with our deps (`image`, `pdfium-render`) and that it builds without network access at build time | M0 | done |
| S3 🔽 | **Recognizer:** load PaddleOCR-VL-**1.8** from `models/paddleocr-vl-1.8/` with `oar-ocr-vl` on CPU; OCR one text crop and one table crop; compare against the Python reference output. If 1.8 does not load, record why and evaluate alternatives (1.6, or a llama.cpp GGUF backend) | M0 | done |
| S4 | **GPU build portability:** build with the platform accelerator features (`oar-ocr-vl` `cuda` on Windows/Linux, `metal` on macOS, enabled per target); verify that (a) on an accelerated machine both stages use it, (b) the same binary, with its bundled libs, starts and runs on CPU when the CUDA driver/runtime is absent (simulate by hiding the libraries if no second machine is available), and (c) the binary is relocatable: copying the binary and its bundled libs to another folder still works. Record the result | S2, S3 | done: written finding, checks moved to T7.1/T7.2 (D-13) |
| S5 | Spike review: summarise findings and propose any SPEC changes. **Stop for the user's approval** | S1–S4 | done: approved by the user (D-14) |

## M2 — Core skeleton (no models)

| ID | Task | Dep | Status |
|---|---|---|---|
| T2.1 | Domain types: `Document`, `Page`, `Region`, `RegionClass`, `BBox`, `Polygon`, `Content`, `Source`; serde round-trip tests | S5 | done |
| T2.2 | Error model (`thiserror`) and exit-code mapping as in SPEC §4; table-driven tests | T2.1 | done |
| T2.3 | CLI definition (clap derive) for all SPEC §4 flags and subcommands; parsing tests, including invalid combinations | T2.2 | done |
| T2.4 | Page-range parser (`1-3,7,10-`) with property-style edge-case tests | T2.3 | done |
| T2.5 | Device selection: `select(requested, probes) -> StagePlan` as a pure function; env/flag precedence; full truth-table tests with fake probes (probes include CUDA compute capability; < 8.0 counts as unusable, D-12) | T2.3 | done |
| T2.6 | `ProgressEvent` enum and channel; a no-op renderer and a recording renderer for tests | T2.1 | done |
| T2.7 | Model locator: resolve paths (flag, then env, then default); `models/manifest.toml` format; sha256 verify; `scry models list/verify/where`; tests with temporary dirs | T2.3 | done |
| T2.8 | `scry doctor` built on probe traits; snapshot test of the plain output | T2.5, T2.7 | done |

## M3 — Ingest

| ID | Task | Dep | Status |
|---|---|---|---|
| T3.1 | Fixture generator extended: PNG/JPEG (with EXIF rotation)/WebP/TIFF multi-page, a text PDF, a scanned-style PDF, and corrupt and empty files | T2.1 | done |
| T3.2 | Image ingest with EXIF orientation; tests for each format | T3.1 | done |
| T3.3 | PDF ingest: rendering at `--dpi`, page selection, text-layer extraction (gated on PDFium being present) | T3.1, S1 | done |
| T3.4 | Text-layer usability heuristic plus `--ocr auto|always|never`; decision recorded | T3.3 | done |
| T3.5 | Input discovery: multiple inputs, directories, `--recursive`, unsupported-type errors, partial-failure handling (exit code 3) | T3.2 | done |

## M4 — Layout

| ID | Task | Dep | Status |
|---|---|---|---|
| T4.1 | `trait LayoutDetector` plus a fake implementation | T2.1 | done |
| T4.2 | Preprocessing (resize, normalise, tensor layout) checked against values dumped by the Python reference | S2 | dropped: preprocessing happens inside `oar-ocr-vl` (D-9); parity is checked end to end in T4.4 |
| T4.3 | Mapping `oar-ocr-vl` layout output to domain `Region`s: thresholds, page coordinates, class mapping, reading order (unit-tested on synthetic detector output) | T4.1 | done |
| T4.4 | `oar-ocr-vl` PP-DocLayoutV4 detector wired up behind `LayoutDetector`; gated parity test against `reference_layout.py` output (IoU ≥ 0.95) | S2, T4.3 | done |

## M5 — Recognition + assembly

| ID | Task | Dep | Status |
|---|---|---|---|
| T5.1 | `trait Recognizer` plus a fake; mapping from region class to task prompt | T2.1 | done |
| T5.2 | `oar-ocr-vl` recognizer adapter (greedy decoding); gated test on crops | S3, T5.1 | done |
| T5.3 | Pipeline orchestration that emits `ProgressEvent`s; end-to-end tests with fake detector and recognizer | T4.1, T5.1, T2.6 | done |
| T5.4 | Markdown writer (tables, formulas, figure placeholders); snapshot tests | T5.3 | done |
| T5.5 | JSON writer plus `docs/output-schema.md` (`schema_version`); snapshot tests | T5.3 | done |
| T5.6 | Text writer; stdout vs `-o` directory behaviour; `--save-figures` | T5.4 | done |
| T5.7 | Gated end-to-end parity test against the Python reference pipeline (edit distance ≤ 0.02) | T4.4, T5.2, T5.4 | done |

## M6 — Terminal UI

| ID | Task | Dep | Status |
|---|---|---|---|
| T6.1 | Choose UI crates (record the decision); renderer trait; TTY/NO_COLOR/width detection, injectable for tests | T2.6 | done |
| T6.2 | Plain renderer; snapshot tests from scripted event sequences | T6.1 | done |
| T6.3 | JSON-lines renderer; schema test | T6.1 | done |
| T6.4 | Rich renderer: header, spinner status lines, ⎿ step tree, ✓/✗ with timings, progress bars | T6.1 | done |
| T6.5 | Summary table and error boxes with hints; narrow-terminal fallback | T6.4 | done |
| T6.6 | Rich output for `doctor` and `models` | T6.4, T2.8 | done |

## M7 — GPU + performance

| ID | Task | Dep | Status |
|---|---|---|---|
| T7.1 | Real accelerator probes (Candle CUDA/Metal) feeding into T2.5; gated GPU tests | S4, T2.5 | done |
| T7.2 | Verify on real hardware the S4 checks (D-13): same binary runs on CPU without CUDA libraries and on a pre-Ampere GPU; relocatable with bundled libs. If not: runtime loading, then /DELAYLOAD, then two packages | T7.1 | blocked: deferred to the user's GPU machines (D-40) |
| T7.3 | Batch region recognition where the backend supports it; measure the gain | T5.2 | done |
| T7.4 | `docs/BENCHMARKS.md`: pages per second on CPU vs GPU on the fixture set | T7.1 | blocked: CPU numbers done; GPU numbers wait for GPU hardware |

## M8 — Release

| ID | Task | Dep | Status |
|---|---|---|---|
| T8.1 | `scripts/release.{sh,ps1}`: release profile (strip, LTO); assemble the per-platform package (binary + bundled PDFium library + `LICENSES/`); test that the **packaged** binary runs `--version` and `doctor` from a fresh temporary folder | M7 | done |
| T8.1b | CI workflow (GitHub Actions matrix: windows-latest, ubuntu-latest, ubuntu-24.04-arm, macos-latest) running the verification gate and the packaging smoke test. Commit the workflow only; pushing is up to the user | T8.1 | done |
| T8.2 | README: install, model setup, usage examples, troubleshooting | T8.1 | done |
| T8.3 | Final review pass against SPEC; update the spec version; tag only on the user's request | T8.2 | done |
| T8.4 | Fix: `--save-figures` Markdown links break on input names with spaces; end-to-end CLI test; release v0.1.1 | T8.3 | done |

---

## Session notes / blockers

<!-- Append dated notes: what was done, red→green evidence, blockers, downloads requested. -->

**2026-12-10 — T0.1 done.** User chose the name `scry`. Renamed `pocr`→`scry` and
`POCR_`→`SCRY_` across AGENTS.md, SPEC.md, MILESTONES.md, TASKS.md, models/README.md and
.cargo/config.toml (D-5). Flattened the nested `pocr-bootstrap/pocr/` bootstrap into the repo
root, keeping the newer top-level AGENTS.md. No git repo yet, so no commit; the work goes into
the T0.2 initial commit. Next: T0.2.

**2026-12-10 — T0.2 done.** `git init -b main`. Verified `.gitignore` with `git check-ignore`:
`target/`, `tools/.venv/`, `.uv/`, `models/*` (except README/manifest), `vendor/`, `.cache/`,
`.claude/settings.local.json` and `*.snap.new` are ignored; `.cargo/config.toml` and
`tools/uv.toml` are tracked. Added `.gitattributes` forcing LF (D-6).

**2026-12-10 — T0.3 done.** `cargo init --name scry` (edition 2024); `src/lib.rs` + `src/cli/`
+ thin `src/main.rs`; `[lints]` + `clippy.toml` (D-7). Red: `tests/cli_smoke.rs` failed with
`Unexpected stdout, failed var.starts_with("scry 0.1.0")` (stdout was "Hello, world!").
Green after adding `clap` derive. Gate: fmt, clippy -D warnings and tests all pass.

**2026-12-10 — T0.4 done.** `tools/` uv project `scry-tools` (Python 3.12 pinned in
`tools/.python-version`, pytest dev dependency). `scripts/uv.sh` and `scripts/uv.ps1` both print
`D:/Omega/Repos/pocr/.uv/cache` and `.../.uv/python`; the venv interpreter is
`tools/.venv/Scripts/python.exe`. `tools/.venv`, `.uv/`, `__pycache__` and `.pytest_cache` are
git-ignored. `tools/tests/test_smoke.py` passes through both wrappers. Note: uv 0.10 warns that
`--project` with `uv init` is deprecated; this only affects re-running init, not other commands.

**2026-12-10 — T0.5 done; M0 complete.** `scripts/check.sh` and `scripts/check.ps1` run fmt,
clippy, cargo test, the gated model tests (when `SCRY_MODEL_TESTS=1`) and pytest (when
`tools/tests` exists). The pass case exits 0. One failure was injected per step and both scripts
exited non-zero each time: fmt 1/1, clippy 101/101, cargo test 101/101, pytest 1/1 (sh/ps1).
The git executable bit is now set on `scripts/check.sh` and `scripts/uv.sh`, so they run
directly on Linux/macOS. Next: S1 (PDFium spike).

**2026-12-10 — S2/S3 blocked on user downloads.** Requested:
`PaddlePaddle/PaddleOCR-VL-1.6` (all files, ~1.93 GB) → `models/paddleocr-vl-1.6/`;
`PaddlePaddle/PP-DocLayoutV3_safetensors` (all files, ~133 MB) → `models/pp-doclayoutv3-src/`.
Sizes and sha256 values recorded in `models/manifest.toml`. Finding to raise at S5:
`oar-ocr-vl` 0.11.2 (2026-12-03) supports PaddleOCR-VL v1/1.5/1.6/1.8 and loads
PP-DocLayoutV2/V3/V4 natively in Candle (chosen by the checkpoint's `model_type`). Its default is
PaddleOCR-VL-1.8 + PP-DocLayoutV4. This might make the ONNX layout export unnecessary.
SPEC unchanged pending user decision.

**2026-12-10 — S1 done (GO, D-8).** Red: `tools/tests/test_make_fixtures.py` failed with
`FileNotFoundError: ...tools\make_fixtures.py`; `tests/pdfium_spike.rs` failed with
`error[E0432]: unresolved import scry::ingest`. Green: `tools/make_fixtures.py` writes the
deterministic `tests/fixtures/text-1page.pdf` (647 bytes); `build.rs` fetches and verifies
PDFium chromium/8179; `scry::ingest::pdfium` binds it, renders page 1 to RGB (612×792 at
72 dpi, black box and white background pixels checked) and extracts "Hello scry 12345".
A deliberately wrong pinned sha256 fails the build (exit 101) and extracts nothing. Not a
gated test: the build guarantees the library, so the test always runs. Only verified on
Windows x86_64 so far.

**2026-12-10 — Spec v0.2 (D-9, user-approved).** The user asked for the latest model versions
and native Rust if no platform or GPU/CPU support is lost. Switched to PaddleOCR-VL-1.8 +
PP-DocLayoutV4 through `oar-ocr-vl` (Candle), and dropped ONNX Runtime. Rewrote S2, S3, S4,
T4.3, T4.4, T7.1 and T8.1; dropped T4.2. The user explicitly authorised the agent to download
the weights (they have no HF CLI). Downloaded with `huggingface_hub` through
`scripts/uv.sh run --with`, with `HF_HOME=.cache/hf` (in the repo), pinned to the revisions in
`models/manifest.toml`. Incident: stopping the first (1.6/V3) background download left its
Python child running. It was found, stopped by PID, and its partial files were removed.

**2026-12-10 — S2 done (GO, D-10).** Red: `tests/layout_spike.rs` failed with `error[E0433]:
cannot find module or crate oar_ocr_vl`; pytest `AttributeError: ... write_layout_page_png`.
Green: native V4 output equals the transformers reference (8/8 regions, same order, within
0.01 px). Negative check: changing one reference label made the test fail ("reference region
... chart ... has no match"). New: `tools/reference_layout.py`, `tests/fixtures/layout-page.png`
(90 KB) + `layout-page.reference.json`; tools deps transformers, torch, torchvision, scipy,
pillow. Model tests now run with `--release`. Open from D-8: in release builds, test
executables cannot find PDFium (no dev fallback). Fix before a PDF model test is needed.

**2026-12-10 — S3 done (GO, D-11).** Red: pytest `AttributeError: ... REGION_CROPS`. The Rust
test passed on its first run (the dependencies already existed from S2), so a negative check
stands in for the red step: a corrupted table reference made it fail with
"edit distance 0.1116 > 0.02". Green: identical tokens on both crops, edit distance 0.0.
New: `tools/reference_recognize.py`, `tests/fixtures/crop-{text,table}.png` plus reference
JSON, `tests/recognize_spike.rs`. Fixed a release-only `unused_mut` warning in `bind()`.
Next: S4 (GPU build portability).

**2026-12-10 — S4 pre-check (not started; needs a user decision).** Dev machine: GTX 1060
Max-Q (compute capability 6.1), driver 566.36, CUDA 12.9; `cl.exe` is not on PATH. The
`oar-ocr-vl` README says its `cuda` feature's custom kernels, and `candle-flash-attn`, need
compute capability ≥ 8.0 (Ampere or newer). They are compiled for the oldest GPU that
`nvidia-smi` detects at build time. So pre-Ampere NVIDIA GPUs, including this machine's,
would run on CPU under D-9. Options for the user: accept CPU fallback below sm80;
investigate Candle CUDA without `oar-ocr-vl`'s `cuda` feature (generic kernels); or a
per-stage hybrid. S4 waits for this decision.

**2026-12-10 — D-12 (user):** accept CPU fallback for NVIDIA GPUs below compute capability 8.0.
SPEC §3 and T2.5 updated.

**2026-12-10 — S4 closed with a written finding (D-13); S5 review written (D-14).** No local
CUDA build: the dev GPU is pre-Ampere, and the build is slow and may not accept VS 2026.
Found that Candle links CUDA at load time (`cudarc` `dynamic-linking`), a risk for
"one package runs without CUDA"; checks moved to T7.1/T7.2. **Waiting for user approval of
D-14 before M2.**

**2026-12-10 — S5 approved by the user; M1 complete. T2.1 done (D-15).** Red:
`tests/document_types.rs` failed with `error[E0432]: unresolved import scry::document`.
Green: 5 tests (round trip, documented JSON shape, figure without a path, all 25 V4 labels
map both ways, bbox validation). Non-ASCII and space-containing input paths are covered by the
round trip.

**2026-12-10 — T2.2 done.** Red: `tests/exit_codes.rs` failed with `error[E0432]: unresolved
import scry::error`. Green: `scry::error::{Error, ExitStatus}`, with table-driven tests for all
six codes, error → status mapping, batch outcome (`for_batch`: all ok 0, mixed 3, all failed 1),
a hint for missing models, and clap usage errors exiting with 2. `main.rs` maps errors to exit
codes once T2.3 adds the run path.

**2026-12-10 — T2.3 done (D-16).** Red: `tests/cli_parse.rs` failed with `E0432` (missing
`scry::cli` types and `parse_from`). First green run found two clap issues, both fixed:
a global flag before a subcommand counted as a conflict (`args_conflicts_with_subcommands`
removed), and `--layout-threshold -0.1` was read as a flag (`allow_negative_numbers`).
7 parse tests, including invalid combinations, exit 2, and help lists every option.

**2026-12-10 — T2.4 done (D-17).** Red: `tests/page_ranges.rs` failed with `E0432 unresolved
import scry::ingest::pages`. Green: `scry::ingest::pages::PageRanges` (`FromStr`, `Display`,
`contains`, `resolve`). 6 example tests and 3 proptest properties (Display round trip; resolve
is sorted, unique and agrees with `contains`; arbitrary text never panics). `--pages` now
parses into `PageRanges`.

**2026-12-10 — T2.5 done.** Red: `tests/device_select.rs` failed with `E0432 unresolved import
scry::device`. Green: `scry::device::{requested_device, select}`, both pure. Flag beats
`SCRY_DEVICE`, which beats auto; an invalid env value is a usage error, but only if it is
used. The first usable GPU wins; CUDA needs a successful init and compute capability ≥ 8.0
(D-12). `auto` falls back to the CPU with a reason (no GPU support compiled, no GPU found,
GPU too old with its name and "8.0", init error). `gpu` fails with `GpuUnavailable` (exit 5).
8 table-driven tests with fake probes. Real probes arrive in T7.1.

**2026-12-10 — T2.6 done.** Red: `tests/progress_events.rs` failed with `E0432 unresolved
import scry::events / scry::ui`. Green: `scry::events::{ProgressEvent, ProgressSink, Step,
FileOutcome}` (durations carried in events; `mpsc::Sender` is a sink that ignores a closed
receiver) and `scry::ui::{Renderer, pump, NoopRenderer, RecordingRenderer}`. 5 tests: ordered
delivery across threads with finish() on close, direct recording, no-op, emitting to a closed
channel does not panic, sinks are Send + Sync. Serde for the JSON-lines mode comes in T6.3.

**2026-12-10 — T2.7 done (D-18).** Red: `tests/models_locator.rs` failed with `E0432 unresolved
import scry::models`. Green: 8 tests (resolution order with dev fallback, builtin manifest,
manifest validation, per-file status with a non-ASCII temp dir, `require`, `where_text`, CLI
`verify` exits 4 on an empty dir, `list`/`where` exit 0). Manual check on the real models:
all 4 files `verified`.

**2026-12-10 — Gate slip, fixed.** Commit 2a3873b (T2.7) was made while `scripts/check.sh`
failed (clippy `type_complexity` in `tests/models_locator.rs`): the agent's command chain
checked grep's exit status instead of the gate's. Fixed in the next commit with a `Row` type
alias. From now on the gate's own exit code decides whether to commit.

**2026-12-10 — T2.8 done (D-19); M2 complete.** Red: `tests/doctor.rs` failed with `E0432
unresolved import scry::doctor / scry::ui::doctor`. Green: report from probe traits; 2
reviewed `insta` snapshots (healthy CUDA machine; pre-Ampere GPU with PDFium and models
missing). The first draft of the broken snapshot repeated the GPU name in the reason; that
was fixed before accepting. ASCII-only check; the CLI exits 4 on an empty models dir. On the
dev machine `scry doctor` reports Ready (CPU, PDFium found, all model files present).
**M2 exit criteria met:** `scry --help` and `scry doctor` work and are tested, argument
parsing is tested, and device selection is fully unit-tested. Next: M3, T3.1 (fixture
generator extended). Per D-14, consider the CI gate job (part of T8.1b) now.

**2026-12-10 — M3 started; T3.1 done.** The user deferred CI (T8.1b) to the end; they may test
on physical devices instead. Red: 8 new pytest cases failed with `AttributeError: ...
FIXTURES`. Green: `tools/make_fixtures.py` now has a `FIXTURES` registry (name → bytes
builder) that drives `main()`. New fixtures: a 120×80 marker picture (red block top-left) as
PNG, BMP, lossless WebP and an EXIF-orientation-6 JPEG stored rotated; a 3-page TIFF (three
grey shades); `text-3page.pdf` ("Page n of 3"); `scanned-1page.pdf` (image only, no text
layer); `corrupt.png`, `truncated.jpg`, `corrupt.pdf`, `empty.png`, `empty.pdf`, `notes.txt`.
All are deterministic and under 500 KB (largest: scanned PDF, 123 KB). Existing fixtures
regenerate byte-identically. `.gitattributes` marks webp/tif(f)/bmp/jpeg as binary.

**2026-12-10 — T3.2 done (D-20).** Red: `tests/ingest_images.rs` failed with `E0432 unresolved
import scry::ingest::image`. Green: 7 tests: PNG/BMP/WebP/EXIF-6 JPEG all give the upright
120×80 marker; the 3-page TIFF gives 3 pages in order; non-ASCII and space paths work; the
format comes from content, not extension; corrupt, truncated, empty, unsupported and missing
files give `Error::Input` naming the file.

**2026-12-10 — T3.3 done (D-21).** Red: `tests/ingest_pdf.rs` failed with `E0432 unresolved
import scry::ingest::pdf`, `E0425 bind_from_dir`. After the first green pass, a release run
failed `non_ascii_paths_work` with `PdfiumLibraryBindingsAlreadyInitialized`, because the
bindings are process-global. A regression test (8 threads must get one shared instance) failed
with `E0425 shared`. Green: `pdfium::shared()` / `shared_from_dir()`. 8 tests: page count,
72 and 200 dpi sizes (612×792, 1700×2200), the text layer of each page, `--pages` against the
page count (including "selects no pages"), a scanned PDF with no text but visible pixels,
page 0 and page 4 rejected, corrupt/empty/missing files, non-ASCII paths. Passes in debug and
in release (3 release runs). `pdfium_spike.rs` superseded and removed.

**2026-12-10 — T3.4 done (D-22).** Red: `E0432 unresolved import scry::ingest::text_layer`,
`E0599 no method text_layer`. Green: 7 pure tests (character and garbage counting; 8-char
threshold boundary; 90% image coverage boundary; garbled text; the `--ocr` decision table for
auto/always/never; the CLI-to-library mapping) and 1 PDF test (text fixture: coverage < 1%,
usable; scan fixture: coverage > 99%, not usable).

**2026-12-10 — T3.5 done (D-23).** Red: `E0432 unresolved import scry::ingest::discover`.
Green: 9 tests covering ordered explicit inputs with the kind sniffed from content (a PDF named
.jpg); a sorted depth-first recursive walk that skips notes.txt; a directory without
`--recursive` as a per-input error; unsupported, missing and empty inputs; duplicate removal
across spellings; an empty directory as an error; a batch that continues past failures with
exit 3 and FileFinished for every entry; exit 0/1/3; missing models stopping the batch with
exit 4 after one call. Open item for the run wiring: a directory expanding to several files
needs `--output` (see D-23).

**2026-12-10 — M3 complete.** Exit criteria met:
- Every supported format loads from fixtures (T3.2, T3.3).
- Page ranges work against real page counts (T3.3).
- Corrupt, empty and unsupported files give clean per-file `Error::Input` (T3.2, T3.3, T3.5).
- Text-layer detection is tested on synthetic stats and on real PDFs (T3.4).

Next: M4, T4.1. The PaddleX post-processing choice for T4.3 is still open (see S5).

**2026-12-10 — M4 started; T4.1 done.** Red: `E0432 unresolved import scry::layout`. Green:
`layout::{RawRegion, LayoutDetector (Send + Sync), FakeLayoutDetector}`. Backends return the
model's label, score and pixel box in reading order; mapping to domain types is T4.3. Three tests:
the fake returns its regions and records page sizes; a failing fake gives
`Error::Inference { stage: "layout" }`; the trait works as a `Send + Sync` trait object.

**2026-12-10 — T4.3 done (D-24).** The user asked for the best recommendation on S5 item 2,
and D-24 records it: PaddleX-equivalent post-processing in production, raw output in the
parity test. Red: `E0432 unresolved imports scry::layout::{DEFAULT_LAYOUT_THRESHOLD,
LayoutRegion, to_layout_regions}`. Green: 7 example tests covering order, the inclusive
threshold, the default 0.3, clipping and normalising, dropping degenerate/off-page/NaN boxes,
the unknown-label error, and every V4 label mapping; plus 1 proptest (output is always on
the page, non-empty, above the threshold, and numbered 1..n).

**2026-12-10 — T4.4 done (D-25); M4 complete.** Red: `E0432 unresolved import
scry::layout::oar`. Green: 2 non-gated tests (an empty models dir gives ModelMissing, exit 4,
with a hint; the 0.3 default equals `PpDocLayoutV4::DEFAULT_SCORE_THRESHOLD`) and 2 gated
tests (raw parity with the Python reference through the production path; PaddleX filtering
removes the duplicate and keeps all content). On the first run my own "not invented" check
was too strict: IoU ≥ 0.99 fails because PaddleX snaps boxes to whole pixels. It is now
"corners within 1 px". A mutation check showed the duplicate assertion fails when filtering
is off. `SCRY_MODEL_TESTS=1 scripts/check.sh` passes (layout 2/2 in 8 s; recognizer parity
still passes).
**M4 exit criteria met:** gated parity is IoU ≥ 0.95 on the fixture, and the mapping is
unit-tested without the model (T4.3). Next: M5, starting with T5.1.

**2026-12-10 — M5 started; T5.1 done (D-26).** Red: `E0432 unresolved import
scry::recognize`. Green: 6 tests covering class→task for all 25 classes (the official mapping),
the prompts, task output→typed Content, the fake answering per task and recording calls,
the failing fake giving a recognize-stage error, and `Send + Sync`.

**2026-12-10 — T5.2 done (D-27).** Red: `E0432 unresolved import scry::recognize::oar`; then
`E0277 RefCell<TrimmableKvCache> cannot be shared between threads`, fixed with a `Mutex`.
Green: 4 non-gated tests (edit-distance helper; our prompts equal oar's; the 4096 limit;
an empty models dir gives exit 4) and 1 gated test (text and table crops through the
production adapter: edit distance 0.0; table output is HTML). The spike test was superseded.

**2026-12-10 — T5.3 done (D-28).** Red: `E0432 unresolved import scry::pipeline`. Green: 8
tests with fakes:
- An image page through layout, crop and recognition (ids and orders, outward pixel crops,
  figures never recognised).
- Table, formula and chart tasks.
- The exact event sequence.
- TIFF page selection.
- The native text-layer path on text-3page.pdf (1700×2200 at 200 dpi; one native region).
- Scanned PDFs and `--ocr always` going through the models.
- `--ocr never` on a scan giving an empty page.
- Layout, recognize, corrupt-file and no-pages errors.

**2026-12-10 — T5.4 done (D-29).** Red: `E0433 cannot find output in scry`. Green: 5 unit
tests (simple table to pipe table; th, entities and ragged rows; merged cells, nesting, junk
and empty tables kept as HTML; a single page without markers; an empty document) and 1
reviewed `insta` snapshot covering every content kind, furniture filtering, a native page
and an empty page.

**2026-12-10 — T5.5 done (D-30).** Red: `E0432 unresolved import scry::output::json`. Green:
1 reviewed snapshot, plus tests for valid JSON with one trailing newline, page round-trips
through serde, a `/` input path, run metadata (models with 40-char revisions, device
strings, elapsed_ms), and `docs/output-schema.md` mentioning every emitted key and the
current version.

**2026-12-10 — T5.6 part 1 (D-31).** Red: `E0432` for `scry::output::{text, Format,
OutputNames}` and `scry::pipeline::FigureTarget`. Green: 7 tests:
- a reviewed text snapshot (furniture and figures left out, tab tables, merged-table
  fallback, form-feed page break) and an empty document;
- format extensions;
- stem-based names with case-insensitive `-2` suffixes, including non-ASCII names;
- figure crops saved and linked (the crop is the red marker block; seals included);
- no figures directory without figures.

Part 2 (still to do) wires the run into the CLI: stdout versus `-o`, writing files, and
exit codes.

**2026-12-10 — T5.6 done (D-31, D-32).** Part 2 red: 8 `tests/run_cli.rs` cases failed
(the binary still said "not implemented"). Green: all 8 pass:
- native PDF to Markdown on stdout with an empty models dir (no model load);
- JSON and txt with `--pages`;
- `-o` with two same-stem inputs (`text-3page.md`, `text-3page-2.md`, nothing on stdout);
- a corrupt input giving exit 3 while the good file is still written;
- a directory expanding to 2 files without `-o` giving exit 2;
- an image or `--ocr always` with no models giving exit 4 with the hint;
- `--device gpu` giving exit 5;
- `-q` still reporting errors.

Manual check: the release binary on `layout-page.png` with the real models gives correct
Markdown (heading, 3 paragraphs, a pipe table, the page number left out) in about 99 s on
CPU.

**2026-12-10 — T5.7 done (D-33); M5 complete.** Red: 4 new pytest cases failed (no
`tools/reference_pipeline.py`). Green: task table, whole-pixel crops, and dedupe rules
(21 pytest pass). The reference was generated in 4 min 44 s on CPU. Gated Rust test: 7/7
regions with the same labels and order, edit distance 0.0 per region and for the page. The
mutation check fails it at 0.0278. `SCRY_MODEL_TESTS=1 scripts/check.sh` passes.
**M5 exit criteria met:**
- `scry file.pdf` produces correct Markdown and JSON (run_cli tests, plus the release binary
  on the layout page).
- Snapshot tests cover md, json and txt; gated parity holds for layout, recognition and
  end to end.
- The JSON schema is documented (`docs/output-schema.md`).

Next: M6 (terminal UI), starting with T6.1.

**2026-12-10 — M6 started; T6.1 done (D-34).** Red: `E0432` for
`scry::ui::{Mode, TermInfo, choose_mode, color_enabled, NARROW_WIDTH}`, `E0061` (pump arity)
and `E0609` (no ticks field). Green: 6 tests covering auto/explicit/quiet modes; `NO_COLOR`
(an empty value is ignored), `--no-color`, and no ANSI outside rich mode; the default width
and narrow threshold; pump ticking while idle and finishing; pump without ticks.

**2026-12-10 — T6.2 done (D-35).** Red: `E0432` for `common::events` and `scry::ui::plain`.
Green: 5 tests: 2 reviewed snapshots (plain run, quiet run) from a shared scripted event
sequence (`tests/common/events.rs`), no ANSI in plain output, the stdout target, and
duration formats. `main` now renders through a channel and a renderer thread; the run_cli
tests still pass.

**2026-12-10 — T6.3 done (D-36).** Red: `E0432 scry::ui::json`; later `E0425 run_error_json`.
Green: 5 tests covering one line per event and none for ticks; a reviewed 23-line snapshot;
`v` and `event` on every line; every event name and key documented (all 9 kinds); the
run-level error line (exit_code 5 with the doctor hint). Manual check: `--progress json`
gives JSON lines on stderr for a real run and for `--device gpu` (exit 5).

**2026-12-10 — T6.4 done (D-37).** Red: `E0432 scry::ui::rich`. During green, the narrow
snapshot showed the status line truncated to the bar with the counts lost. Fixed: narrow
drops the bar and long paths are shortened from the left (new test). My first width test
also measured committed lines, which may wrap by design; it now checks live lines only.
Green: 7 tests:
- reviewed snapshots of the mid-run screen (status, tree, bars), the final screen (only
  committed lines), and the narrow mid-run screen (no tree; counts kept);
- live lines fit 40, 70 and 100 columns;
- colour codes only when enabled;
- ticks animate the spinner.

`main` wires rich mode with an 80 ms tick and falls back to plain without VT support. Not
yet verified on a real interactive terminal: the agent's shell captures stderr through a
pipe. The user should check it visually.

**2026-12-10 — T6.5 done (D-38).** Red: `E0432 error_box, pages_per_second`. Green: 6 tests
in `tests/ui_summary.rs`:
- reviewed snapshots: the final screen with its box and table, the narrow final screen
  (no box or table, hint kept), and a 60-column wrapped box;
- a table too wide for the terminal falls back to a totals line;
- box rows all have equal width and fit the terminal;
- the narrow error form;
- pages-per-second formatting.

The `ui_rich__rich_final` snapshot was re-reviewed, since it now shows the box and table.
Rich mode in `main` boxes run-level errors. Not seen on a real interactive terminal.

**2026-12-10 — T6.6 done (D-39); M6 complete.** Red: `E0432 ReportStyle, render_rich`;
`E0061 models_cmd::run` arity. During review, the rich doctor snapshot lost the difference
between missing and damaged files (both `✗`); fixed by adding "(missing)". Green:
- 3 new doctor tests: rich healthy and broken snapshots, colour only on request;
- 4 in `tests/ui_reports.rs`: a rich `models verify` snapshot, plain output staying ASCII,
  colour gating, and the `ReportStyle` choice for tty, pipe, plain, json, rich, `--no-color`
  and `NO_COLOR`.

The existing plain doctor and models snapshots and CLI tests are unchanged. Manual check:
`scry models list --progress rich` through a pipe gives symbols and colour, and `scry doctor`
through a pipe stays plain.

M6 exit criteria are met. There are snapshots for plain, quiet, JSON-lines, rich (mid-run,
final, narrow) and summary/boxes. Narrow and NO_COLOR behaviour are tested (ui_env,
ui_rich, ui_summary, ui_reports). Still to do: a visual check of rich mode in a real
interactive terminal, which the agent's piped shell cannot show.

Next: M7 (GPU + performance), starting with T7.1. It needs a compute-capability ≥ 8.0
GPU for the real probes (D-12), and this machine has a GTX 1060.

**2026-12-10 — T7.3 done (D-41).** Red: `E0560 PipelineOptions has no field batch_size`,
`E0599 FakeRecognizer::batches`; then the per-device default test (`left: 8`, before it was
lowered to 4). Green:
- the fake pipeline test: batches [2, 2, 1], the same output as unbatched, and progress
  1/5…5/5;
- the model parity test now runs at batch 1 and batch 4. Both have edit distance 0.0000 in
  every region. Times: 73.0 s and 76.1 s, so the CPU default is 1.

**2026-12-10 — T7.1 done (D-40).** The user decided: CPU-only here, GPU as a separate build.
Red, on a `cuda-probe` build with `SCRY_GPU_TESTS=1`: "left: [] right: [("NVIDIA GeForce
GTX 1060 with Max-Q Design", (6, 1))]". Green: the real CUDA driver probe. The GPU tests
pass here:
- the probe matches `nvidia-smi`;
- `auto` explains the CPU fallback;
- the GPU layout test skips (no usable GPU).

`doctor` and `--device gpu` were checked by hand. The gate now uses default features, with
an opt-in GPU step. The `cuda` build and the GPU layout test were written but not run.
T7.2 is deferred to the user's GPU machines.

**2026-12-10 — T7.4 CPU half.** `docs/BENCHMARKS.md` records release-build CPU timings on
the i7-8750H (`layout-page.png` 95.2 s, `scanned-1page.pdf` 136.7 s, text-layer PDF
0.02 s). The GPU rows and T7.2 wait for the user's GPU machines. M7 is otherwise complete
(T7.1 and T7.3 are done).

**2026-12-10 — T8.1 done (D-42).** The user asked to finalise the CPU version; the GPU parts
of M7 stay deferred. Red:
- `tools/tests/test_third_party.py` failed to import (no module yet);
- `cargo build --profile dist` warned "could not locate the release output folder", and
  `target/dist` had no PDFium.

Green:
- 2 pytest cases;
- the build.rs fix (PDFium now in `target/dist`; the debug build unchanged);
- `scripts/release.sh` and `scripts/release.ps1` both build, package and pass the smoke
  test from a temporary path with spaces and non-ASCII characters. The binary is 13 MB,
  stripped.

Negative check: without `pdfium.dll` in the package, doctor reports `MISSING PDFium`, so the
smoke test's `ok PDFium` check fails as intended. The `--cuda` option was written but not
run.

**2026-12-10 — T8.1b done (D-43), not run.** `.github/workflows/ci.yml`:
- `gate` and `package` jobs on the 4 target runners;
- a manual `cuda-package` job (untested).

It parses as YAML (checked with PyYAML in a temporary uv environment). Supporting changes:
- the reference-only Python dependencies moved to a `reference` group, and tools pytest
  passes (23) without them;
- `release.sh` is safe with an empty array on old bash; its re-run passes; it is now
  executable in git.

Running the workflow (pushing) is up to the user.

**2026-12-10 — T8.2 done.** `README.md` covers install (two packages, build from source,
CPU and CUDA), model setup, usage with an option table, exit codes, troubleshooting,
development and the license status. `models/README.md` (shipped in the package) is now
user-facing.

Red: `tests/readme.rs` failed with "README.md: NotFound". Green: every long option in
`scry --help`, the doctor and models commands, and exit codes 0–5 are documented. The test
fixes its own option parsing (`--output)`); a mutation that drops `--dpi` fails it. The
example output uses the measured `layout-page.png` run (7 regions, about 1m 35s).

**2026-12-10 — T8.3 done (D-44); CPU version final.** The review found that
`-v/--verbose` did nothing. Red: "verbose_flags_log_diagnostics_to_stderr" panicked with no
log lines. Green: tracing on stderr (info and debug), checked by hand with a real model run
("model loaded … OarLayoutDetector … OarRecognizer"). `--help` takes about 12 ms. SPEC
updated to v0.3.

Remaining, all GPU work for the user:
- T7.2;
- T7.4's GPU half;
- the CUDA CI job (manual, untested);
- Metal on real hardware.

Also needed before publishing: choose scry's license, and tag v0.1.0 only on request.
CI is committed but not run (pushing is up to the user).

**2026-12-10 — License (D-45).** The user chose MIT, in Mohammad Ishrak Abedin's name. The
LICENSE file, Cargo metadata, README and SPEC are updated, and the release scripts ship
`LICENSE`. Afterwards, `v0.1.0` was tagged at the user's request.

**2026-12-10 — CI fix after the first push.** The Linux and macOS jobs failed at
`cargo fmt` on `src/ingest/pdfium.rs`. Its test-only `#[path = "../../../../build/…"]` sat
inside the inline `tests` module, so the path started from the non-existent
`src/ingest/pdfium/tests/`. Windows normalises `..` as text; POSIX resolves it on disk.
Reproduced with Git Bash's POSIX path lookup. Fixed by declaring the module at file scope
(`../../build/…` from `src/ingest/`). Regression test: `tests/portable_paths.rs` requires
file-scope `#[path]` attributes that resolve step by step; it fails on the old code. Tag
`v0.1.0` was moved to the fix at the user's request.

**2026-12-10 — CI round 2 (D-46).** Linux ARM: FP16 target feature for aarch64 Linux; the
README states the CPU requirement. macOS: the CLI tests follow the real probe (Metal on
Macs). run_cli passes 10 of 10 here. The ARM and macOS fixes are only verifiable in CI.

**2026-12-10 — Branch rule (D-47).** v0.1.0 was packaged on all four platforms. From now
on, work happens on `dev`, created from `main` at v0.1.0. CI runs the gate only on `dev`;
packaging runs for `main`, `v*` tags and manual runs. Next: the user's GPU work (T7.2, T7.4
GPU half) on `dev`.

**2026-12-10 — T8.4 done (D-48).** A real `--save-figures` run worked (crop saved, JSON path
right, `-o` required), but the Markdown link for `field report.png` was
`![image](field report_figures/p1-r3.png)`, which CommonMark viewers do not render. Red:
`figure_links_are_valid_markdown_destinations_for_any_input_name` failed with
`left: "![image](field report_figures/p1-r3.png)\n"`. Green: figure link segments are
percent-encoded. New fixture `figure-page.png` and a model-gated CLI test (37 s on CPU),
which fails on the old writer with "`![image](field%20report%20ü_figures/p1-r3.png)`
missing". Released as v0.1.1 at the user's request.
