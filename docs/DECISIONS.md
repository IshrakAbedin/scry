# Decision log

Append-only. Format: `## D-<n> — <title> (YYYY-MM-DD)`, then Context / Decision / Consequences.
To revise a decision, add a new entry that supersedes the old one. Do not edit past entries.

## D-1 — Language and core stack (2026-12-08)

**Context:** A single-binary local OCR CLI with a polished terminal UI and automatic GPU/CPU
selection, developed with the Claude Code CLI.
**Decision:** Rust (stable, edition 2024). ONNX Runtime (`ort`) runs PP-DocLayoutV3;
`oar-ocr-vl` (Candle) runs PaddleOCR-VL-1.6; `pdfium-render` handles PDFs. Python (uv,
contained in `tools/`) is used only for build-time helpers and reference comparisons.
**Consequences:** Every risky integration is verified first in M1 spikes. A llama.cpp/GGUF
recognizer stays possible behind `trait Recognizer`.

## D-2 — Dependency and download policy (2026-12-08)

**Decision:** Rust dependencies are managed only through `cargo add/remove/update`; Python
dependencies only through `uv add`. Agents never download model weights or native libraries;
the user does, following the paths in `models/manifest.toml`.

## D-3 — Cross-platform targets and native library bundling (2026-12-08)

**Context:** The app must work on Windows, Linux and macOS without asking users to install
ONNX Runtime or PDFium.
**Decision:** Targets are Windows x86_64, Linux x86_64/aarch64, and macOS arm64. ONNX
Runtime is statically linked (`ort` `download-binaries`) or, where an execution provider
needs shared libraries, fetched by the build and bundled next to the binary
(`copy-dylibs`). No system ORT, and no `ORT_DYLIB_PATH` for users. PDFium follows the same
rule. Build caches live in `.cache/` inside the repo (`ORT_CACHE_DIR` set in
`.cargo/config.toml`). The GPU driver and CUDA/cuDNN are not bundled; when they are
absent, the app falls back to the CPU.
**Consequences:** Execution-provider features are enabled per target. Releases are
per-platform packages with bundled libraries and license notices. Spikes S1, S2 and S4
verify this.

## D-4 — Python helper project (2026-12-08)

**Decision:** `uv` and `cargo` are preinstalled system tools. A separate uv project in
`tools/` sits alongside the Rust crate for fixtures, model export, reference comparisons
and other agent tasks. It is always invoked through `scripts/uv.{sh,ps1}` so that caches
and interpreters stay in the repo.

## D-5 — Project name `scry` (2026-12-10)

**Context:** The bootstrap used the placeholder name `pocr` (task T0.1). The bootstrap files
were also delivered nested in `pocr-bootstrap/pocr/`, next to a newer top-level `AGENTS.md`.
**Decision:** The user chose `scry` as the project, crate and binary name. The env-var prefix
becomes `SCRY_` (`SCRY_MODELS_DIR`, `SCRY_DEVICE`, `SCRY_MODEL_TESTS`, `SCRY_GPU_TESTS`,
`SCRY_NATIVE_CACHE_DIR`). The bootstrap was flattened so the repo root is the top-level folder,
keeping the newer `AGENTS.md` (which adds `vendor/` to §7).
**Consequences:** `cargo init --name scry` in T0.3. Name availability on crates.io was not
checked; check before any publish. The on-disk folder is still named `pocr`; renaming it is
up to the user and does not affect the build.

## D-6 — LF line endings via `.gitattributes` (2026-12-10)

**Context:** The dev machine has `core.autocrlf=true`, which would check out `scripts/*.sh`
with CRLF and break bash.
**Decision:** A committed `.gitattributes` with `* text=auto eol=lf` (common binary types
marked `binary`). This is repo-local and does not change any global git config.
**Consequences:** Every text file has LF in the working tree on every OS. PowerShell reads
LF scripts fine.

## D-7 — `clap` (derive) for the CLI; lint policy (2026-12-10)

**Context:** T0.3 needs `--version`; SPEC §4 needs subcommands and many flags.
**Decision:** `clap` with the `derive` feature (major dependency), added now instead of in T2.3
because it is the natural way to implement `--version`. Lints: `unsafe_code = "deny"` (not
`forbid`, so a documented local `#[allow]` stays possible for native-library glue),
`clippy::all`, and `unwrap_used`/`expect_used` as warnings. `clippy.toml` allows them in tests.
The gate's `-D warnings` turns every warning into an error.
**Consequences:** Library code must use `?` and `thiserror` errors, never unwrap.

## D-8 — PDFium: pinned prebuilt shared library, fetched by build.rs and bundled (2026-12-10)

**Context:** Spike S1. AGENTS.md §8a prefers static linking. The standard prebuilt source,
`bblanchon/pdfium-binaries`, ships only shared libraries. A static PDFium is a large C++
build for each of our four targets.
**Decision:** Use `pdfium-render` 0.9.7 (default `pdfium_latest` = chromium/8179) with the
matching pinned release `chromium/8179` of bblanchon/pdfium-binaries. `build.rs` downloads the
target's `.tgz` (build-dependencies `ureq`, `sha2`, `flate2`, `tar`), verifies the sha256 pinned
in `build/pdfium_assets.rs`, and extracts the library and `LICENSE` to
`.cache/native/pdfium/chromium-8179/<asset>/`. It then copies the library into the target
profile directory next to the binary. At runtime `ingest::pdfium::bind()` loads it by explicit
path: the executable's folder, `deps/`'s parent, and in debug builds only the repo cache path
(baked in as `SCRY_PDFIUM_DEV_LIB_DIR`). It never uses a system install. The cache path is
needed because Cargo 1.100's build-dir layout puts test executables under
`target/<profile>/build/<pkg>/<hash>/out/`. A sha256 mismatch or failed download fails the
build with a clear message. Targets without a pinned asset only get a build warning.
Also: `image` is added with `default-features = false` (feature `png`). image 0.25.10's
default features need `exr ^1.74`, which is missing from the index, and the formats are chosen
in M3 anyway.
**Consequences:** The first build needs network access (about 4 MB); later builds are offline.
The release package (T8.1) must ship the library and PDFium's `LICENSE` next to the binary.
`cargo test --release` would not have the dev fallback; revisit if needed. Only Windows x86_64
has been verified locally. The other three targets are pinned but unverified until CI (T8.1b)
or S4.
**Go/no-go:** **GO.** On Windows x86_64, PDFium renders a fixture page to RGB (612×792 at
72 dpi, pixels checked) and extracts its text layer.

## D-9 — Native Rust models: PaddleOCR-VL-1.8 + PP-DocLayoutV4 via `oar-ocr-vl` (2026-12-10)

**Context:** SPEC v0.1 used PaddleOCR-VL-1.6 with PP-DocLayoutV3, and ran layout through ONNX
Runtime after a Python ONNX export. `oar-ocr-vl` 0.11.2 (2026-12-03, Apache-2.0) loads
PP-DocLayoutV2/V3/V4 **and** PaddleOCR-VL v1/1.5/1.6/1.8 straight from the safetensors
checkpoints in Candle, with `cuda` and `metal` features. Its dependencies are Candle,
`tokenizers` (with `onig`, a C library compiled and linked statically by its build) and
`image`. It has no ONNX Runtime. The latest official releases are PaddleOCR-VL-1.8
(2026-08-31) and PP-DocLayoutV4 (2026-08-25), and `oar-ocr-vl`'s own page parser pairs them.
**Decision (approved by the user):** Use the latest models, PaddleOCR-VL-1.8 and
PP-DocLayoutV4, pinned to HF revisions in `models/manifest.toml`. Run both stages natively in
Rust through `oar-ocr-vl`, behind our own `LayoutDetector`/`Recognizer` traits. Drop ONNX
Runtime, the ONNX export script and the `ORT_CACHE_DIR` setting. SPEC goes to v0.2.
**Trade-off checked:** GPU coverage is unchanged in practice. The recognizer, which does most
of the work, was already Candle-only (CUDA/Metal) in v0.1. Only the layout stage loses its
candidate ORT backends (DirectML for AMD/Intel GPUs on Windows; CoreML on macOS, which Metal
replaces). All four targets remain supported on CPU.
**Consequences:** S2 becomes a native layout spike with Python-reference parity; T4.2 is
dropped. S4 must confirm that a `cuda` build still starts on machines without CUDA (it depends
on how Candle/cudarc loads CUDA) and that `candle-flash-attn` (compute capability ≥ 8.0)
does not stop older GPUs from running. We depend on one community crate for both models, and
the traits keep it swappable.

## D-10 — S2 result: native PP-DocLayoutV4 is at parity; model tests run in release (2026-12-10)

**Context:** Spike S2 (D-9). Parity reference: `tools/reference_layout.py` runs the official
`transformers` implementation (`PPDocLayoutV4ForObjectDetection`, transformers 5.27 + torch
2.15 CPU; torchvision and scipy are needed by its image processor and post-processing).
**Finding:** On `tests/fixtures/layout-page.png` (synthetic page: title, 3 text blocks, heading,
ruled table, page number), `oar-ocr-vl` 0.11.2 `PpDocLayoutV4` on CPU returns the same 8
regions, classes and reading order as the reference, with boxes equal to within 0.01 px and
scores to 1e-4. Inference takes about 2.7 s per page (release, CPU, Windows x86_64).
Comparison rules: threshold 0.3, and a region at score ≥ 0.4 must match a same-class region
with IoU ≥ 0.95 on the other side. The score margin keeps borderline duplicates (the title is
also `doc_title` at 0.35) from making the test flaky. Both sides compare raw detector output
(`LayoutPostprocessOptions::default()`, no NMS or containment filtering). The PaddleX-style
filtering that oar-ocr-vl uses by default for V4 is a pipeline choice, decided in T4.3.
**Decision:** Model tests run with `cargo test --release -- --ignored` (check scripts and
AGENTS.md updated), because Candle in debug builds is impractically slow. `oar-ocr-vl` and
`serde_json` are dev-dependencies for now; T4.4 promotes `oar-ocr-vl` when the production
`LayoutDetector` wraps it.
**Go/no-go:** **GO**, CPU on Windows x86_64. GPU (CUDA/Metal) and the other targets are covered
by S4.

## D-11 — S3 result: native PaddleOCR-VL-1.8 is token-identical to the reference (2026-12-10)

**Context:** Spike S3 (D-9). Reference: `tools/reference_recognize.py` follows the model card's
Transformers usage (native `PaddleOCRVLForConditionalGeneration` in transformers 5.27, float32
CPU, the same prompts and `max_pixels = 1280·28·28`) with greedy decoding.
**Finding:** On a text crop (`OCR:`) and a table crop (`Table Recognition:`) from the layout
fixture, `oar-ocr-vl` 0.11.2 `PaddleOcrVl` on CPU generates **exactly the same token ids** as
the reference (120 and 86 tokens), so the edit distance is 0.0. Speed (release, CPU, Windows
x86_64): model load 5.3 s and about 7 tokens/s, versus about 1.5–2 min per crop for the Python
reference. Tables come out as OTSL (`<fcel>…<nl>`); `oar-ocr-vl`'s task post-processing turns
them into HTML (used in T5.2/T5.4).
**Also fixed:** in release builds, `ingest::pdfium::bind` had an unneeded `mut` (the dev
fallback is debug-only), which gave a warning that the debug-mode clippy gate cannot see.
**Go/no-go:** **GO**, CPU on Windows x86_64. GPU and the other targets are covered by S4.

## D-12 — NVIDIA GPUs below compute capability 8.0 fall back to the CPU (2026-12-10)

**Context:** The S4 pre-check found that `oar-ocr-vl`'s `cuda` feature (custom kernels plus
`candle-flash-attn`) needs compute capability ≥ 8.0. The dev machine's GTX 1060 is 6.1.
The options were: accept CPU fallback, investigate generic Candle CUDA without those kernels,
or a hybrid backend.
**Decision (user):** Accept it. Pre-Ampere NVIDIA GPUs are treated as "no usable GPU".
**Consequences:** The device probe (T2.5/T7.1) must check the compute capability as well as
driver presence. `--device auto` uses the CPU on such GPUs; `--device gpu` fails with an
actionable message; `scry doctor` reports the GPU, its compute capability and the 8.0
requirement. CUDA builds must set `CUDA_COMPUTE_CAP` explicitly (≥ 80), not rely on
`nvidia-smi` on the build machine. S4 checks that such a binary starts and runs on CPU on a
machine with an older GPU, which this dev machine is.

## D-13 — S4 result: deferred to GPU hardware; linking risk recorded (2026-12-10)

**Context:** Spike S4 (GPU build portability). The dev machine has only a pre-Ampere GPU
(GTX 1060, compute capability 6.1; see D-12) and no Mac, so check (a), "an accelerated
machine uses the GPU", cannot run here. A local CUDA build would compile `candle-flash-attn`
and the CUDA kernels (slow), and CUDA 12.9 may reject Visual Studio 2026 (v18) as the nvcc
host compiler. The agent chose this (user delegated the call).
**Finding (from manifests, not yet from a build):** `candle-core` 0.11 enables `cudarc`
0.19.10 with `dynamic-linking`, so the CUDA libraries (driver, cuBLAS, cuRAND, NVRTC) are
linked at load time. If that holds, a `cuda` build **will not start** on a machine without
those libraries, which would break SPEC §3's "one package that runs without CUDA". `cudarc`'s
own default is runtime loading with `fallback-dynamic-loading`; whether our crate can select
it despite Candle's choice (feature unification) is unverified.
**Decision:** S4 has a written finding instead of a test (M1 allows this). Its checks move to
T7.1 and T7.2, to run on an Ampere-or-newer NVIDIA machine and in CI (T8.1b):
(a) both stages use the GPU; (b) the same binary starts and runs on CPU when the CUDA libraries
are absent, and on a pre-Ampere GPU; (c) the binary plus bundled libraries are relocatable.
If (b) fails: try runtime loading in `cudarc` first. On Windows, delay-loaded DLLs
(`/DELAYLOAD`) are an alternative. Otherwise ship two packages (`scry` with CUDA and
`scry-cpu`) as SPEC §3 already allows. Metal (macOS) uses system frameworks and has no such
issue.
**Go/no-go:** **GO with risk.** CPU is proven on Windows (S1–S3). GPU packaging is the main
open risk, and it is isolated in M7.

## D-14 — S5 spike review (2026-12-10)

| Spike | Result | Evidence |
|---|---|---|
| S1 PDFium | GO (Windows x86_64) | Pinned chromium/8179 fetched by build.rs, sha256-verified, bundled; render + text tests (D-8) |
| S2 Layout | GO (CPU) | Native PP-DocLayoutV4 equals the transformers reference (8/8 regions, within 0.01 px) (D-10) |
| S3 Recognizer | GO (CPU) | Native PaddleOCR-VL-1.8 is token-identical to the transformers reference (D-11) |
| S4 GPU portability | GO with risk, deferred | Pre-Ampere GPUs use the CPU (D-12); CUDA load-time linking risk, checks moved to T7.1/T7.2 (D-13) |

**Spec changes already approved:** v0.2 (native Rust, 1.8 + V4; D-9) and the compute
capability ≥ 8.0 rule (D-12).
**Proposed, needing approval:** none to the SPEC itself. Notes for later tasks:
1. **T3.3:** fix PDFium discovery for release-build test executables (D-8 open point) before
   any PDF test runs in `--release`.
2. **T4.3:** choose the layout post-processing for the pipeline. Proposal: `oar-ocr-vl`'s
   PaddleX-equivalent filtering (its V4 default, which matches the official pipeline). The
   S2 parity test keeps comparing raw output.
3. **T7.x:** the D-13 fallback order (runtime loading, then delay-load, then two packages).
4. Only Windows x86_64 has been exercised. Linux and macOS first build in CI (T8.1b); consider
   moving T8.1b's gate-only CI job earlier, right after M2.
**Next:** M2 (core skeleton, no models), starting with T2.1, once the user approves.

## D-15 — Domain types and their JSON shape (2026-12-10)

**Context:** T2.1. The JSON writer (T5.5) and every later stage share these types.
**Decision:** `scry::document` holds `Document { input, pages }`,
`Page { number (1-based), width, height, regions }` and
`Region { id, class, bbox, polygon?, score, order (1-based), source, content }`.
`RegionClass` is the 25-label PP-DocLayoutV4 set, serialised as the model's own label strings.
`Content` is internally tagged (`{"kind": "text" | "table" | "formula" | "chart" | "figure",
...}`): tables carry HTML, formulas carry LaTeX, figures an optional saved-crop path.
`Source` is `ocr` or `native`. `BBox` serialises as `[x1, y1, x2, y2]`. `BBox::new` accepts
corners in any order, but deserialisation rejects inverted boxes. Coordinates and scores are
`f64`, so values round-trip through JSON exactly (an `f32` widens to a different `f64`).
New major dependency: `serde` (derive), the standard for this.
**Consequences:** Run metadata (model versions, devices, timings) and `schema_version` are
added in T5.5 together with `docs/output-schema.md`.

## D-16 — CLI parsing rules (2026-12-10)

**Context:** T2.3 (SPEC §4).
**Decision:** clap derive, with the main command's `<INPUT>...` next to the `doctor` and
`models [list|verify|where]` subcommands (`models` alone means `list`). `--models-dir`,
`--progress`, `--no-color`, `-q` and `-v` are global. `--device` and `--models-dir` are plain
`Option`s: env fallbacks (`SCRY_DEVICE`, `SCRY_MODELS_DIR`) are resolved by pure functions in
T2.5/T2.7, so the tests never touch process-wide env vars. Usage errors (exit 2) also cover:
`-q` with `-v`; more than one input without `--output`; `--save-figures` without `--output`;
`--dpi` outside 50..=1200 (below 50 text is unreadable, above 1200 pages get huge);
`--layout-threshold` outside 0..=1. `bin_name` is fixed to `scry`, so help text is the same on
every OS. A directory as the single input without `--output` is checked after discovery
(T3.5). Until the run path exists, valid invocations print "not implemented yet" and exit 1.

## D-17 — Page selection semantics (2026-12-10)

**Context:** T2.4. `--pages` applies to every input in a batch, and documents differ in length.
**Decision:** The syntax is comma-separated items `a`, `a-b` or `a-` (1-based, inclusive),
with whitespace allowed and overlaps and any order accepted. The result is sorted and
deduplicated. Rejected: empty selections or items, page 0, reversed ranges, a missing start
(`-3`), and non-numbers. Rejections are usage errors (exit 2) through clap's value parser.
Pages past a document's end are ignored, so `--pages 1-3` works on a 2-page file. If a
selection matches no page of a document, that is an error for that document. Property tests
use `proptest` (dev-dependency).

## D-18 — Model locator and the `models` subcommand (2026-12-10)

**Context:** T2.7 (AGENTS.md §7, SPEC §7).
**Decision:** `models/manifest.toml` is embedded in the binary (`include_str!`), so `scry`
knows its expected models anywhere. Format: `[[model]] {dir, repo, revision}` and
`[[file]] {path, size, sha256}`, with `/`-separated paths that must lie inside a listed model
dir. The models dir is the `--models-dir` flag, else a non-empty `SCRY_MODELS_DIR`, else
`models/` next to the binary. Debug builds fall back to the repo's `models/` when nothing
exists next to the binary (dev convenience, like PDFium in D-8). `scry models list` checks
presence and size (exit 0); `verify` also checks sha256 (exit 4 if anything is missing or
damaged); `where` prints source URL (pinned revision), destination and approximate size.
Reports go to stdout because they are the command's output. `models::require` gives the
pipeline a `ModelMissing` error (exit 4, hint `scry models where`). New dependencies: `toml`
(manifest), `sha2` (runtime hashing, already a build dependency), `tempfile` (dev).

## D-19 — `scry doctor` (2026-12-10)

**Context:** T2.8 (SPEC §5).
**Decision:** `doctor::build_report` turns `DoctorProbes` (GPUs, PDFium, model files) into a
`DoctorReport`; `ui::doctor::render_plain` prints it to stdout as ASCII (tags `ok`, `--`,
`MISSING`, `BAD`; no colours). The rich version comes in T6.6. Exit 0 means ready for a CPU
run (PDFium and every model file present); otherwise 4. A missing or too-old GPU is a `--`
note, not a failure. **Deviation from SPEC §5:** model files are checked for presence and size
only, not sha256, because hashing about 2 GB takes several seconds. The report says so and
points to `scry models verify`. `ingest::pdfium::locate()` finds the library without loading
it. `device::probe_system()` reports no GPU backend until the accelerator features exist
(T7.1). Snapshots (`insta`) use fake probes, so they are the same on every OS.

## D-20 — Image ingest (2026-12-10)

**Context:** T3.2 (SPEC §2.1).
**Decision:** `ingest::image::load_image_pages` reads the file, detects the format from its
content (`image::guess_format`), and decodes PNG/JPEG/WebP/BMP with `image` (features now
`png,jpeg,webp,bmp,tiff`, still without default features; see D-8). The orientation from
`ImageDecoder::orientation()` is applied immediately. TIFF goes through the `tiff` crate
directly (the same version `image` uses), because `image` only decodes the first frame:
every page is returned, 8-bit RGB/RGBA/Gray/GrayA and 16-bit RGB/Gray are converted to RGB,
and each page's Orientation tag is honoured. Other TIFF colour types are a clear per-file
error. All failures are `Error::Input` (exit 1 per file) naming the file: empty file,
unreadable, unsupported format, decode error.
**Consequences:** Whole files are read into memory. That is fine for documents; revisit if
very large TIFFs show up.

## D-21 — PDF ingest and one shared PDFium binding (2026-12-10)

**Context:** T3.3 (SPEC §2.1); the open D-8 follow-up about release-mode tests.
**Decision:** `ingest::pdf::PdfFile` opens a document, reports its page count, resolves
`--pages` against it (`selected_pages`), and renders one 1-based page at a time at a given
DPI (scale factor `dpi / 72`), plus that page's text layer. Pages are rendered on demand, so
the whole document is never held in memory. Missing, empty and damaged files, and page
numbers outside the document, are `Error::Input` naming the file.
pdfium-render's bindings are **process-global**: binding a second time fails with
`PdfiumLibraryBindingsAlreadyInitialized`. That broke parallel tests in release mode and
would also break any second binding in the app. So `ingest::pdfium::shared()` binds once,
behind a `OnceLock` plus a mutex for the first bind, and returns `&'static Pdfium`.
The raw bind functions are now private. `shared_from_dir(dir)` lets tests bind the
build cache (`SCRY_PDFIUM_DEV_LIB_DIR`) when the release-mode test executable is not next
to the copied library. This settles the D-8 follow-up without env hacks. The old
`pdfium_spike.rs` test was superseded by `tests/ingest_pdf.rs` and removed.

## D-22 — Text-layer heuristic and `--ocr` (2026-12-10)

**Context:** T3.4 (SPEC §2.1: "extractable text over a threshold character count, and no
page-covering image").
**Decision:** `ingest::text_layer` (pure logic) judges `TextLayerStats` measured by
`PdfFile::text_layer`. The checks run in this order:
1. **Page-covering image:** one image object whose bounds, clipped to the page box, cover
   at least **90%** of the page area. This catches scans, including scans that carry an
   invisible OCR layer; the PaddleOCR-VL output is preferred over an unknown older OCR.
2. **Too little text:** fewer than **8** non-whitespace characters. A page with only a page
   number or a heading of a few letters gets OCR, because its real content may be vector
   paths or small images.
3. **Garbled:** more than **10%** of those characters are U+FFFD or private-use code points,
   which usually means a font without a usable ToUnicode map.

`--ocr auto` uses the text layer only when it passes all three checks. `--ocr always` OCRs
every page. `--ocr never` never runs the models and uses whatever text layer exists, even an
empty one. The renderer should show a note for such pages (T6.x). The thresholds are constants,
not flags. Revisit them with real documents in M8.

## D-23 — Input discovery and batch failures (2026-12-10)

**Context:** T3.5 (SPEC §2.1 "Directories", "Unsupported or corrupt input"; §4 exit codes).
**Decision:** `ingest::discover::discover(inputs, recursive)` returns one
`Result<InputFile, Error>` per file, in input order.
- **Explicit files:** the kind (image or PDF) is sniffed from the first bytes, so misnamed
  files work. Missing, empty and unsupported files become `Err` entries in their place.
- **Directories:** a directory needs `--recursive` (a literal reading of the spec);
  without it, the directory is a per-input error that names the flag. With it, the walk is
  depth first and sorted by name for deterministic output. Supported extensions are
  pdf/png/jpg/jpeg/webp/bmp/tif/tiff, matched case-insensitively. Other files in the walk are
  skipped quietly, because directories often hold unrelated files. Symlinked directories
  are not followed. A directory with no supported files is an error, not a silent success.
- **Duplicates:** a file reached twice (by canonical path) is processed only the first time.

`run_batch(entries, sink, process)` runs each `Ok` entry and continues past failures. It
emits `FileFinished` for every entry (discovery errors included) and then `RunFinished`. The
exit status follows `ExitStatus::for_batch` (0 / 1 / 3). Exception: an error with exit 4
(missing models or library) or exit 5 (GPU unavailable) stops the batch at once and wins,
since it would repeat for every file.
**Open:** "several inputs need `--output`" is checked in `cli::validate` on the raw inputs.
A single directory that expands to several files must get the same check when the run is
wired up (T6.x).

## D-24 — Layout post-processing and mapping to domain regions (2026-12-10)

**Context:** T4.3 (SPEC §2.2) and the open S5 question about which post-processing the
pipeline uses. The user asked for the best recommendation.
**Decision (post-processing):** production uses **`oar-ocr-vl`'s PaddleX-equivalent
filtering** (`LayoutPostprocessOptions::paddlex()`, its V4 default). It applies same-class and
cross-class NMS, containment and overlap filtering, image-area limits and inline-formula removal,
which mirrors the official PaddleOCR-VL pipeline that PP-DocLayoutV4's thresholds were tuned
for. Raw output contains near-duplicates: on the S2 fixture the title is also reported as
`doc_title` at 0.35. Each duplicate would be recognised twice, which costs a full VLM call and
repeats the text in the output. The S2 parity test keeps comparing **raw** output, because
`reference_layout.py` (transformers) has no PaddleX filtering. The backend test in T4.4
also checks that filtered output is a duplicate-free subset of raw output.
**Decision (mapping):** `layout::to_layout_regions(raw, page, threshold)` is pure:
- The threshold is inclusive (`score >= threshold`). The default is
  `DEFAULT_LAYOUT_THRESHOLD = 0.3`, from the reference config and the same as oar's default.
- Non-finite scores and coordinates are dropped. Corners are normalised, boxes are clipped
  to the page image, and boxes left with no area are dropped.
- Page coordinates are rendered-image pixels (D-15), so no rescaling is needed.
- An **unknown label is an error** (`Error::Inference`, stage `layout`, pointing to
  `scry models verify`) rather than silently dropped content. It means the model files do
  not match this build.
- The model's reading order is kept and renumbered 1..n after filtering.
- Polygons are not filled: `PpDocLayoutV4::detect` returns enclosing rectangles. Deformation
  and rectification (SPEC §2.2) are out of scope for v0.1.

## D-25 — Production layout backend (2026-12-10)

**Context:** T4.4 (SPEC §2.2).
**Decision:** `layout::oar::OarLayoutDetector::load(models_dir, device, threshold, post)`
wraps `oar_ocr_vl::pp_doclayout::PpDocLayoutV4` behind `LayoutDetector`.
- The model directory is checked first with `models::require`, so missing or incomplete files
  give `Error::ModelMissing` (exit 4, with a `scry models where` hint) before anything loads.
- Devices map to oar's strings (`cpu`, `cuda:N`, `metal`; `device_name`). If this build
  cannot create the device, that is `Error::GpuUnavailable` (exit 5). Candle's `Device` type
  is not re-exported by oar-ocr-vl, so scry never names it.
- `PostProcessing::PaddleX` is the default (D-24). `PostProcessing::Raw` exists for parity.
  `PpDocLayoutV4` is `Send + Sync`, so the trait bound holds with no wrapper.
- `oar-ocr-vl` 0.11.2 moved from a dev-dependency to a normal dependency, as planned in
  D-10. `Cargo.lock` did not change. Accelerator features per target come in T7.1.
**Verified on the fixture page (CPU, release):** raw output matches the transformers reference
(8 regions; confident ones within IoU ≥ 0.95, same class and order). PaddleX output has 7
regions: the `doc_title` duplicate of the title (score 0.35) is removed, nothing is invented
(each box is a raw box snapped to whole pixels, corners within 1 px), and every confident raw
region is still covered. A mutation check (PaddleX option returning raw output) makes the
duplicate assertion fail. `tests/layout_spike.rs` was superseded by `tests/layout_backend.rs`
and removed.

## D-26 — Recognizer seam and region-class tasks (2026-12-10)

**Context:** T5.1 (SPEC §2.3).
**Decision:** `recognize::Recognizer` (`Send + Sync`) has one method,
`recognize(&crop, Task) -> String`, and greedy decoding is the backend's job. Batching comes
later (M7), as an extra method with a default. `Task` is `Text | Table | Formula | Chart`,
with the PaddleOCR-VL prompts ("OCR:", "Table Recognition:", "Formula Recognition:",
"Chart Recognition:"). `task_for(class)` **mirrors the official pipeline**, as implemented in
`oar-ocr-vl`'s `doc_parser::task_for_element_type`:
- table → Table, chart → Chart;
- display_formula and inline_formula → Formula; formula_number → Text;
- image, header_image, footer_image and **seal** → no recognition (figure placeholder);
- every other class → Text.

Seal recognition (a "Seal Recognition:" prompt exists) is left out, like the official
default. It could become an option later. `content_for(task, output)` builds the typed
`Content` (Text/Table html/Formula latex/Chart text/Figure).

## D-27 — Production recognizer (2026-12-10)

**Context:** T5.2 (SPEC §2.3).
**Decision:** `recognize::oar::OarRecognizer::load(models_dir, device)` wraps
`oar_ocr_vl::PaddleOcrVl`.
- It runs `models::require` first (exit 4) and then the device check (exit 5), like
  layout (D-25). `Device::backend_name()` now holds the device string for both adapters.
- `recognize` calls `PaddleOcrVl::generate`: greedy argmax decoding plus the model's own task
  post-processing (OTSL tables to HTML, `$$` wrappers stripped from formulas, trimming).
- The limit is **4096 new tokens per region**, the official page parser's default.
- `PaddleOcrVl` keeps its KV cache in a `RefCell` (it is `Send`, not `Sync`), so the
  adapter holds it in a `Mutex`. Calls are serialised; parallelism comes from batching in
  M7. Recovering from a poisoned lock is safe because `generate` clears the KV cache before
  every prefill (checked in the oar-ocr-vl 0.11.2 source).
- Charts: oar's document parser leaves chart recognition **off** by default ("matching
  PaddleX"). SPEC §2.3 asks for chart → Chart, so scry follows the spec (D-26). Revisit if
  chart output turns out poor or slow.
**Verified:** on the S3 crops, production output equals the reference after the same
post-processing (edit distance 0.0 for both text and table), and the table is HTML. Model
load takes about 26 s and each crop 12–14 s on CPU in a release build. `tests/recognize_spike.rs`
was superseded by `tests/recognize_backend.rs`. Shared test helpers moved to
`tests/common/mod.rs`.

## D-28 — Pipeline orchestration (2026-12-10)

**Context:** T5.3 (SPEC §1).
**Decision:** `pipeline::Pipeline::new(&dyn LayoutDetector, &dyn Recognizer, PipelineOptions)`
has `process_file(index, &InputFile, sink) -> Result<Document, Error>`, which fits the
`run_batch` closure (D-23). `PipelineOptions` holds the layout threshold (0.3), `OcrMode`,
the DPI (200) and the page ranges.
- **Page selection applies to every input:** PDF pages and TIFF frames. A single image is
  page 1, so `--pages 2` on a PNG is "selects no pages", a per-file error.
- **Image pages:** decoding happens before `FileStarted`, because the page count is needed
  for it. `Render` then covers taking the page out of the decoded file. Then come Layout
  (`to_layout_regions`), `LayoutFound`, Recognize (one `RegionRecognized` per recognised
  region; figures are not counted and never reach the recognizer) and Assemble.
- **PDF pages:** with `--ocr auto|never`, a `TextLayer` step measures the page and `choose`
  decides (D-22). `--ocr always` skips that step. OCR pages are rendered at `--dpi` and go
  through the image path.
- **Native pages:** one `text` region covering the whole page (pixel size from
  `PdfFile::page_size` at `--dpi`, without rendering), with `source: native`, score 1 and
  the raw text-layer string. An empty text layer gives a page with no regions. Splitting the
  text layer into paragraphs or lines (with PDFium character boxes) is a later refinement.
- **Crops:** whole pixels covering the box (floor of the start, ceiling of the end), at least
  1×1, inside the image. There is no padding yet; T5.7 parity will show whether the official
  pipeline's crop padding matters.
- Region `id` equals `order` for now (1..n per page).
- PDFs use the process-wide `pdfium::shared()` binding (D-21). A release-mode test that
  sends PDFs through the pipeline must call `pdfium::shared_from_dir` first.

## D-29 — Markdown output (2026-12-10)

**Context:** T5.4 (SPEC §2.4).
**Decision:** `output::markdown::render(&Document)` writes regions in reading order, as
blocks separated by blank lines, ending with exactly one `\n` (empty documents give an empty
string).
- `doc_title` becomes `# …`, `paragraph_title` becomes `## …` (each on one line). Other text
  classes become paragraphs, with `\r\n`/`\r` normalised, trailing spaces removed and the
  model's line breaks kept.
- A formula region of class `inline_formula` becomes `$…$`; other formulas become
  `$$\n…\n$$`.
- Tables: `html_table_to_markdown` is a deliberately strict reader. It accepts
  `table/thead/tbody/tfoot/tr/td/th/br`, the first row becomes the header, short rows are
  padded, entities are decoded, `|` is escaped and `br` becomes `<br>`. Anything else
  (`rowspan`/`colspan`, nested tables, unknown tags, stray text) keeps the HTML, as the spec
  asks for merged cells.
- Charts keep the model's text as is.
- Figures with a saved crop become `![label](path)` with `/` separators. Without one they
  become `<!-- label: page N, region R, bbox [x1, y1, x2, y2] -->`, which is invisible when
  rendered but still tells tools where the figure is.
- **Page furniture** (`header`, `footer`, `number`, `header_image`, `footer_image`) is left
  out of Markdown, in the spirit of the official pipeline's Markdown export. JSON keeps it.
- Multi-page documents start each page with `<!-- page N -->`; single pages have no marker.

## D-30 — JSON output and schema version 1 (2026-12-10)

**Context:** T5.5 (SPEC §2.4); D-15 left run metadata and `schema_version` for this task.
**Decision:** `output::json::render(&Document, &RunMetadata)` writes pretty-printed JSON
ending with one `\n`. The shape is
`{schema_version, input, run: {scry_version, models[{name, repo, revision}], devices: {layout, recognize}, elapsed_ms}, pages}`,
and pages keep the D-15 shape.
- `SCHEMA_VERSION = 1`. Added fields do not bump it; removed, renamed or retyped ones do.
- `input` uses `/` separators on every platform (`portable_path`).
- Devices are written as backend strings (`cpu`, `cuda:0`, `metal`).
- Models come from the built-in manifest (pinned revisions).
- The caller passes the metadata in, so snapshots are deterministic. Per-page or per-stage
  timings are left for later (additive).
- `docs/output-schema.md` documents every key. A test collects every key of a rendered
  document and fails if the schema document does not mention it.
- `serde_json` moved from a dev-dependency to a normal dependency.
**Open:** figure paths (`content.path`) must be written relative to the output directory
with `/` separators. T5.6 creates them.

## D-31 — Text output, output names, saved figures (2026-12-10)

**Context:** T5.6 (SPEC §2.4).
**Decision:**
- **Text** (`output::text::render`): regions in reading order, without page furniture or
  figures (D-29), separated by blank lines. Pages are separated by a form feed (U+000C) on
  its own line, as in `pdftotext`. Tables become tab-separated rows, with `br` as a space.
  A table the strict reader refuses falls back to tag stripping (`</tr>` ends a line,
  `</td>`/`</th>` a cell). Formulas are written as their LaTeX.
- **Output names** (`output::OutputNames`): `<out_dir>/<stem>.<ext>`. Inputs that share a
  stem, compared case-insensitively because Windows and macOS file systems are, get `-2`,
  `-3`… in batch order, so runs are deterministic. The figures directory is
  `<name>_figures`.
- **Saved figures** (`--save-figures`, `Pipeline::process_file_with_figures`): each figure
  region (image, header/footer image, seal) is cropped from the page image like recognition
  crops (D-28) and saved as `<name>_figures/p<page>-r<id>.png`. The region's `path` is that
  path relative to the output directory, with `/` separators. The directory is created
  only when there is a figure. Write failures are the new `Error::Output` (exit 1 for the
  file).
- The shared HTML-table reader is now `output::markdown::html_table_rows`, which returns plain
  cell text. Escaping is applied per writer.

## D-32 — The document run in the CLI (2026-12-10)

**Context:** T5.6 part 2 (SPEC §2.4, §4).
**Decision:** `cli::run::run(&RunArgs, models_dir, stdout, sink)` does the following, in order:
1. Device: flag, then `SCRY_DEVICE`, then auto; `select` gives exit 5 for an unusable
   `--device gpu`.
2. Discovery (D-23). **More than one resulting file without `--output` is a usage error
   (exit 2)**, which closes the D-23 open item for directories.
3. `-o` directory: created if missing; failure is `Error::Output`.
4. Emits `RunStarted` and, for auto→CPU, a `Note` with the reason.
5. **Models load lazily**, on the first page that needs them (`Lazy<T>` behind both
   traits). A run over native-text PDFs never loads them and works even with an empty
   models directory. A missing model therefore shows up at the first page that needs it,
   as exit 4, which stops the batch (D-23).
6. `run_batch` with the pipeline. Each document is written to stdout (single input, no `-o`)
   or to `OutputNames` paths (D-31). `--save-figures` passes the planned figures target.
   Per-file JSON metadata includes that file's elapsed time.

Run-level errors (usage, GPU, output directory) return `Err`, and `main` prints
`scry: <error>` plus the hint and exits with the error's code. Until the M6 renderers exist,
`main`'s `StderrReport` sink prints per-file failures (always) and notes (unless `-q`) to
stderr. stdout carries only document output.

## D-33 — End-to-end reference pipeline (2026-12-10)

**Context:** T5.7 (SPEC §6: edit distance ≤ 0.02 against the reference Python pipeline).
**Decision:** The official PaddleX/PaddlePaddle pipeline needs Paddle-format weights. AGENTS.md
§7 does not allow me to download those, and the user's one-time download permission covered
the safetensors models only. So `tools/reference_pipeline.py` is the reference: the
**official models through transformers** (the same S2/S3 reference scripts) plus glue that
does what scry does:
- PP-DocLayoutV4 at 0.3;
- near-duplicate removal (a box is dropped when a more confident box has IoU ≥ 0.95 with it),
  standing in for PaddleX filtering;
- the D-26 class-to-task table;
- whole-pixel crops (D-28);
- greedy PaddleOCR-VL-1.8 with 4096 new tokens.

It writes raw texts, and the Rust test applies the model's task post-processing to them.
This verifies the whole Rust chain (layout, filtering, crops, tasks, recognition,
assembly) against an independent implementation. It does **not** verify that scry matches
PaddleX's own pipeline glue (crop padding, block merging). Revisit if Paddle-format
reference output becomes available.
**Verified:** `tests/pipeline_parity.rs` on `layout-page.png` gives the same 7 regions in
the same order and edit distance 0.0 for every region and for the whole page (CPU, release,
76 s). A one-character change to the reference makes it fail (0.0278). The
`reference_recognize.py` refactor (`load`/`recognize`) still reproduces the S3 reference
token for token.

## D-34 — UI crates and the renderer contract (2026-12-10)

**Context:** T6.1 (SPEC §5 lists `indicatif`, `console`, `comfy-table` and `ratatui` as
candidates).
**Decision:**
- **`console`** is the only UI crate. It covers TTY detection, terminal width, Windows VT
  enabling, cursor movement and clearing, and display width of text. It was already compiled
  in through `oar-ocr-vl` → `indicatif`, so it adds no build cost. New direct dependency
  (major): `console` 0.16.
- **Not `indicatif`:** it draws from its own thread and keeps its own state, so its output
  cannot be snapshot-tested from scripted events (SPEC §5 requires that). The rich renderer
  computes each frame as a pure function of the events seen and an injected time.
- **Not `comfy-table`:** the summary table is small; a hand-written layout with
  `console::measure_text_width` is enough.
- **Not `ratatui`:** an inline viewport adds a large dependency for a few status lines.

Contract: the `Renderer` methods are `render(event)`, `tick(now)` and `finish()`. `pump`
feeds events and ticks the renderer whenever `tick_every` passes with no events (rich mode's
spinner). `now` is the time since the run started, so tests pass fixed values.
`TermInfo { is_tty, width }` is detected once and injected everywhere; unknown width counts
as 80, and narrow means under 60.

Mode rules (`choose_mode`):
- `--progress json` always gives JSON, even with `-q`, so scripts keep their events.
- Otherwise `-q` gives Quiet (errors only).
- `rich` and `plain` are honoured as given.
- `auto` is rich on a TTY and plain otherwise.

Colour (`color_enabled`) is used only in rich mode, and never with `--no-color` or a
non-empty `NO_COLOR`. Plain and JSON never contain ANSI codes.

## D-35 — Plain and quiet rendering; renderer thread (2026-12-10)

**Context:** T6.2 (SPEC §5: plain mode is one line per event, with no ANSI).
**Decision:** `ui::plain::PlainRenderer` prints **finished work**, not every event. That keeps
CI logs calm and the output independent of timing:
- the header (version, input count, devices) and notes;
- `[i/n] path (N pages)`;
- per page: regions found, "recognized N regions in T", and "page p/P done in T (ocr|text
  layer)", where T is the sum of that page's step times;
- per file: the output (or `stdout`) with its time, or the failure plus its hint;
- a final summary line.

`StepStarted` and `RegionRecognized` print nothing. Paths are shown with `/` on every
platform (as in the JSON, D-30). Durations look like `4ms`, `0.4s`, `1m 01s`, `1h 02m`.
**Quiet mode** is the same renderer with `quiet = true`: only failures, as
`scry: <message>` plus the indented hint.
**Wiring:** `main` sends events through an `mpsc` channel to a renderer thread on stderr
(`pump`). The pipeline runs on the main thread. Run-level errors are printed after the
renderer finishes, so lines never interleave. Until T6.3 and T6.4 land, rich and JSON modes
use the plain renderer.

## D-36 — JSON-lines progress (2026-12-10)

**Context:** T6.3 (SPEC §5).
**Decision:** `ui::json::JsonRenderer` writes one object per event to stderr:
`{"v": 1, "event": "<snake_case name>", ...fields}`.
- Durations are `elapsed_ms`, devices are backend strings, paths use `/`.
- `file_finished` has `status: done|failed` with the matching fields.
- Ticks write nothing.
- The event schema has its **own version** (`EVENTS_SCHEMA_VERSION = 1`), separate from the
  document schema, and is documented under "Progress events" in `docs/output-schema.md`.
- **Run-level errors** in JSON mode are a final `{"event": "error", message, hint, exit_code}`
  line instead of text, so stderr stays pure JSON lines.
- `serde_json` now uses the `preserve_order` feature, so keys appear as written (`v` and
  `event` first). Document JSON is unchanged, because its structs serialise in field order
  either way.
- A test collects every event name and key from the scripted run, which covers all 9 event
  kinds, and fails if any is undocumented.

## D-37 — Rich renderer (2026-12-10)

**Context:** T6.4 (SPEC §5).
**Decision:** `ui::rich::RichRenderer` keeps two kinds of output.
- **Committed lines** are printed once and stay: the header (`scry <version> · <devices>`,
  then the models with their 7-character revisions), notes, `✓ path · N pages, M regions →
  output · time` or `✗ message` plus the hint, and a one-line summary (T6.5 replaces it with
  the table and boxes). They are never truncated, so the terminal may wrap them.
- **The live area** is redrawn in place on every event and tick:
  - a status line: spinner, path, page bar, `done/total pages`, elapsed time;
  - below it, a `⎿` tree for the current page: a ✓ label and time for finished steps, a
    spinner for the running one, and a region bar while recognising.
  - Redrawing means cursor up by the previous line count, `\r`, then clear to the end of
    the screen.
  - Live lines are truncated to width − 1 so they never wrap, which would break the
    cursor-up redraw.
  - Under 60 columns the tree and bar are dropped. A long path is shortened from the left
    (`…/report.pdf`) so the counts and time stay visible.
  - The tree is cleared when a page is assembled; the live area is cleared on `finish`.
- **Time comes from an injected clock** (`Box<dyn Fn() -> Duration>`): `main` uses an
  `Instant`, tests use a manual clock. The spinner has 10 braille frames at 80 ms, and `main`
  ticks it every 80 ms while idle.
- **Unicode** (⎿ ✓ ✗ ━ braille) is always used in rich mode. Windows 11's terminal renders it.
- **When rich mode is used:** `main` calls `console`'s `colors_supported()`, which on
  Windows also switches the console to VT processing. Where that fails (legacy console,
  `TERM=dumb`, a pipe with `--progress rich`) the run falls back to plain lines. Colour
  additionally follows `color_enabled` (D-34).
- **Tests** interpret the byte stream with a small virtual screen (`tests/common/screen.rs`)
  and snapshot what is visible.

## D-38 — Summary table and error boxes (2026-12-10)

**Context:** T6.5 (SPEC §5). Candidate crates were `comfy-table` and `indicatif`.
**Decision:** both are hand-written in `ui::rich` on top of `console`'s width measurement,
which avoids adding dependencies for about 150 lines of layout code.
- **Summary table** (rich mode, after `RunFinished`):
  - columns File, Pages, Regions, Time, Pages/s and Output, with numbers right-aligned;
  - one row per **finished** file, and a Total row whose Output cell reads "N of M files
    done";
  - failed files are not rows: they already appear as error boxes, and a file that fails
    before it starts has no path in its event.
  - Pages per second has 2 decimals under 10 and 1 above, and shows `—` for zero time.
  - When the terminal is narrow, or the table would not fit, a single totals line replaces
    it.
- **Error boxes** (`error_box(title, message, hint, width, color)`):
  - rounded corners in red; the text is word-wrapped (words that are too long are split);
  - a blank line, then `hint: …` dimmed;
  - width is at most min(terminal − 1, 80), and smaller when the text is short.
  - Under 60 columns, `✗ message` plus an indented hint replaces the box.
  - Used for failed files and, in rich mode, for run-level errors in `main`. Plain, quiet
    and JSON modes are unchanged.

## D-39 — Rich `doctor` and `models` (2026-12-10)

**Context:** T6.6.
**Decision:** both commands write to **stdout**, so `ReportStyle::choose` applies the
progress-mode rules (D-34) to stdout rather than stderr:
- rich on a VT-capable terminal or with `--progress rich`;
- plain with `--progress plain|json`, or when piped;
- colour per `color_enabled`.

Plain output is byte-for-byte unchanged (ASCII tags `ok -- MISSING BAD`), and its existing
snapshots still pass.

Rich output uses the same layout with these differences:
- `✓` (green) / `!` (yellow) / `✗` (red) instead of the tags;
- bold headings, with explanatory lines and hints dimmed;
- a final `✓ Ready.` or `✗ Not ready: …`.

Because `✗` covers both missing and damaged files, rich doctor adds "(missing)", and rich
`models` shows `size · status`. Run-time warnings and boxes are not used here: the doctor
report is a checklist, not an error.

## D-41 — Batched recognition (2026-12-10)

**Context:** T7.3. `PaddleOcrVl::generate` batches natively: the vision encoder runs on all
crops, then one prefill over left-padded prompts with a padding mask, then joint greedy
decoding until every sequence ends.
**Decision:**
- `Recognizer::recognize_batch(&[(RgbImage, Task)])` has a default that loops over
  `recognize`. `OarRecognizer` and `Lazy` override it.
- The pipeline recognises in reading order, `PipelineOptions::batch_size` crops per call,
  and emits one `RegionRecognized` per crop.
- The default batch size depends on the device (`cli::run::recognition_batch_size`):
  **1 on the CPU, 4 on CUDA/Metal**. There is no CLI flag; the SPEC CLI is unchanged.

**Measured** (CPU, release, `layout-page.png`, 7 regions, 6 recognised):
- Output: batch 4 gives exactly the same output as batch 1 and the reference (edit
  distance 0.0000 in every region).
- Time: batch 1 took 73.0 s, batch 4 took 76.1 s. There is no gain on CPU, because a batch
  runs until its longest crop (the table) is done and Candle's CPU matmuls already use all
  cores.
- The GPU value (4) is a conservative guess. T7.4 measures it on GPU hardware.

## D-40 — GPU builds: separate CUDA binary, real probes, CPU-only gate (2026-12-10)

**Context:** T7.1 and the D-13 checks.
- On this machine, CUDA 12.9's nvcc cannot compile Candle's kernels against MSVC 14.51
  (VS 2026): the STL headers fail static asserts, even with `-allow-unsupported-compiler`.
- `cudarc` refuses `dynamic-loading` together with `dynamic-linking`, and Candle forces
  `dynamic-linking`. So runtime loading (D-13's first fallback) is unavailable without
  patching Candle.
- `dumpbin /dependents` on a `cuda-probe` build shows `nvcuda.dll` as a load-time import.

**Decision (user, 2026-12-10):** CPU-only on the dev machine. GPU support is a **separate
build and binary** that the user will build and test on GPU machines later.

**Features:**
- `cuda`: Candle's CUDA backend plus the probe. Build with `--features cuda` and
  `CUDA_COMPUTE_CAP=80` or higher (D-12).
- `cuda-probe`: the probe only, through `cudarc`'s driver API; no kernels and no nvcc. It
  exists so detection can be tested on machines that cannot build the kernels. It is not
  shipped.
- **Metal** is enabled for every macOS build through target dependencies. It uses system
  frameworks and needs no extra install.

**Probes** (`device::probe_system`):
- `compiled` lists `Cuda` only with `cuda`, and `Metal` only on macOS.
- CUDA: the device count, then name and compute capability for each device, read from a
  driver context.
- Devices at compute capability 8.0 or newer are initialised through
  `candle_core::Device::new_cuda`. In a `cuda-probe` build they report
  "no CUDA kernels" instead.
- No driver means an empty list.
- Metal: `Device::new_metal(0)`, reported as "Apple GPU".

**Packages** (D-13's last fallback, allowed by SPEC §3):
- `scry`: CPU; Metal on macOS. Runs anywhere.
- `scry-cuda`: Windows and Linux x86_64. Needs the NVIDIA driver and the CUDA 12 runtime,
  and will not start without them.

**Gate:** `scripts/check.{sh,ps1}` and AGENTS.md §4 now lint and test with **default
features** instead of `--all-features`, because `cuda` cannot build without the toolkit
(nor on macOS). `SCRY_GPU_TESTS=1` adds a GPU step: clippy and `tests/gpu.rs` with
`SCRY_GPU_FEATURES` (default `cuda` off macOS, empty on macOS), in `target/gpu`.

**Verified here:**
- `cuda-probe` build: `nvidia-smi` and the probe agree (GTX 1060 with Max-Q Design, 6.1).
  `auto` falls back to the CPU with the compute-capability reason. `doctor` shows it.
  `--device gpu` exits 5.
- Clippy with `--features cuda-probe` is clean.

**Not run** (no suitable hardware or toolchain): the `cuda` build, the GPU-vs-CPU layout
test, and Metal (compile-checked only in CI on macOS).

## D-42 — Release packaging (2026-12-10)

**Context:** T8.1 (SPEC §8 package layout).
**Decision:** `scripts/release.{sh,ps1}` build with a new **`dist` profile** (inherits
release; fat LTO, `codegen-units = 1`, stripped symbols). It is kept separate from
`release` so that `cargo test --release` stays reasonably fast to build. They assemble
`dist/scry[-cuda]-<version>-<host triple>/` with:
- the binary and the bundled PDFium library;
- `LICENSES/`: `PDFium-LICENSE` from the pinned archive; `THIRD-PARTY-CRATES.md`, generated
  by `tools/third_party.py` from `cargo metadata --filter-platform <host>` (normal
  dependencies only, transitively, with declared license and repository); `MODELS.md`
  (weights not included, links to the model cards);
- `models/README.md` and `README.md`.

bash produces a `.tar.gz` and PowerShell a `.zip`. `--cuda`/`-Cuda` builds the separate
CUDA package (D-40), with `CUDA_COMPUTE_CAP` defaulting to 80.

**Smoke test** (on by default): copy the package to a fresh temporary folder whose path
has spaces and non-ASCII characters, then run:
- `--version`;
- `doctor` with an empty models directory, which must exit 4 and report PDFium `ok`;
- a text-layer PDF, which must produce output.

**build.rs fix:** cargo sets `PROFILE=release` for custom profiles, so the profile folder
is now found as the parent of `build/` in `OUT_DIR`. `dist/` is git-ignored.

**Open for the user:** scry itself has no license yet (no `LICENSE` file, no `license`
field). Choose one before publishing.

## D-43 — CI workflow (2026-12-10)

**Context:** T8.1b. The user wants the workflow committed and will run it, possibly on
physical machines, later. It has not been run.
**Decision:** `.github/workflows/ci.yml`. It runs on pushes to `main`, pull requests, and by
hand.
- **gate**, on windows-latest, ubuntu-latest, ubuntu-24.04-arm and macos-latest: the stable
  toolchain, then `scripts/check.sh` under bash (Git Bash on Windows). Rust builds are
  cached with `Swatinem/rust-cache`; `.cache/native` (PDFium) and `.uv` with
  `actions/cache`. There are no model weights, so model tests are skipped.
- **package**, after gate, on the same four runners: `scripts/release.ps1` on Windows and
  `scripts/release.sh` elsewhere, including the smoke test. The archive is uploaded as an
  artifact.
- **cuda-package**, only when run by hand with `cuda: true`: Linux x86_64. It installs the
  CUDA 12.9 toolkit (`Jimver/cuda-toolkit`; nvcc, cudart, NVRTC, cuBLAS, cuRAND), sets
  `CUDA_COMPUTE_CAP=80`, runs clippy with `--features cuda`, then `release.sh --cuda
  --skip-smoke`. Expect to tune it: flash-attention kernels take long to compile, and the
  action's version and sub-package names are unverified.

**Supporting changes:**
- `tools/pyproject.toml`: torch, torchvision, transformers and scipy moved to a
  `reference` dependency group (`scripts/uv.sh add --group reference`; versions unchanged
  in `uv.lock`). The gate's `scripts/uv.sh run pytest` then needs only Pillow and pytest,
  instead of several GB of torch/CUDA wheels on every runner. The reference scripts run
  with `scripts/uv.sh run --group reference python tools/reference_*.py`.
- `scripts/release.sh` expands its empty feature array safely under `set -u` in bash older
  than 4.4.
- `scripts/release.sh` is now executable in git.

## D-44 — Final review: verbose diagnostics; SPEC v0.3 (2026-12-10)

**Context:** T8.3, the review of the implementation against SPEC v0.2.
**Gap found and fixed:** `-v/--verbose` was parsed but did nothing. Now `tracing` with a
`tracing-subscriber` fmt layer writes to **stderr** without ANSI:
- by default, warnings only;
- `-v` adds info: the device selected (and why), the input count, and each model load with
  its time;
- `-vv` adds debug: the probe results, each PDF page's text-layer statistics and decision,
  and each recognition batch.

Logs never reach stdout. In rich mode, `-v` switches progress to plain lines, because log
lines would tear the redrawn live area.

**Checked and in line with the SPEC:**
- the CLI options, commands and exit codes (and the README, by test);
- the output formats, including merged-cell tables kept as HTML;
- the UI modes;
- the reference parity (edit distance 0.0 on the fixture page);
- robustness fixtures;
- startup: `--help` takes about 12 ms (target < 100 ms).

**SPEC v0.3 records what was built:**
- two packages, `scry` and `scry-cuda`, replacing S4's single-package hope (D-40);
- the UI crates decided;
- V4 page-deformation rectification is not part of v1;
- the release layout and CI.

The user approved the two-package direction on 2026-12-10.

**Open after v1** (the user's GPU work):
- T7.2: run the CUDA package on Ampere-or-newer hardware;
- the GPU rows in BENCHMARKS.md and the GPU batch size (D-41);
- the CUDA CI job;
- Metal on real hardware;
- a license for scry itself;
- the v0.1.0 tag, only on request.

## D-45 — License: MIT (2026-12-10)

**Decision (user):** scry is released under the MIT License, copyright (c) 2026 Mohammad
Ishrak Abedin. The repository has a `LICENSE` file, and `Cargo.toml` has `license = "MIT"`
(plus `authors` and `description`). The README states it. Release packages include
`LICENSE` at their root, next to the third-party `LICENSES/` folder. This closes the open
point in D-42 and D-44.

## D-46 — First CI run: Linux ARM FP16; device-aware CLI tests (2026-12-10)

**Context:** in the first CI run after the portability fix, Windows and Ubuntu x86_64
passed, and two platforms failed.

**Linux aarch64:**
- **Failure:** `gemm-f16` failed with "instruction requires: fullfp16". `gemm-common`
  0.19.0 (the latest; Candle's CPU matmul) has `#[inline]` FP16 asm helpers without
  `#[target_feature(enable = "fp16")]`, and current rustc checks them in isolation.
- **Decision:** `.cargo/config.toml` sets `-C target-feature=+fp16` for
  `aarch64-unknown-linux-gnu`.
- **Consequence:** the Linux ARM binary requires ARMv8.2-A with FP16 (Graviton2+, Ampere
  Altra, Raspberry Pi 5), which the README states. Raspberry Pi 3 and 4 are out. macOS
  arm64 already includes FP16.
- **Alternative rejected for now:** a `[patch]` with a fixed `gemm-common`. Revisit if
  upstream fixes it, or if older ARM boards matter.

**macOS:**
- **Failure:** two CLI tests assumed "no GPU" (a JSON device of `cpu`; `--device gpu`
  exiting 5). Every macOS build includes Metal (D-40), and the runner has it, so `auto`
  chose Metal and `--device gpu` succeeded. Both behaviours are correct.
- **Decision:** the tests now expect what the real probe selects on the machine running
  them. `gpu_request_uses_a_usable_gpu_or_is_exit_5` expects exit 5 plus the doctor hint
  without a usable GPU, and otherwise success "on <device>".

Neither fix can be verified on the Windows dev machine (no aarch64 target installed, no
Mac). The next CI run checks them.

## D-47 — `dev` branch for development; packaging only for releases (2026-12-10)

**Decision (user):** all future work happens on a `dev` branch, created from `main` at
`v0.1.0`. `main` holds releases and receives merges from `dev` only when the user asks for
a release.

CI runs the gate on every platform for pushes to `dev` and `main` and for pull requests.
The `package` job runs only for pushes to `main`, `v*` tags and manual runs. So a `dev`
push never packages.

AGENTS.md §1 and §4, the README and the workflow header state this. Pushing still happens
only when the user asks, and only the branch or tag they name.

## D-48 — Figure links in Markdown are percent-encoded; release v0.1.1 (2026-12-10)

**Context:** a real `--save-figures` run on `field report.png` wrote
`![image](field report_figures/p1-r3.png)`. CommonMark forbids a raw space in a link
destination, so GitHub, VS Code and other viewers showed the line as text, not the image.
The figures folder is named after the input (D-31), so any input name with a space, or with
`(`, `)`, `<`, `>`, `#`, `?` or `%`, broke the link. JSON was not affected: its `path` is a
plain string.

**Decision:** the Markdown writer percent-encodes each path segment of a figure link
(`output::markdown::link_escape`): ASCII controls, space and `"#%()<>?[\]^`{|}`. Non-ASCII
is left as is: CommonMark allows it and viewers resolve it, and it keeps links readable.
Files on disk keep their plain names. The alternative, a `<…>` destination, was rejected:
fewer renderers support it than `%20`.

**Tests:** a writer test for spaces, brackets, `#`, `%` and non-ASCII; and a model-gated CLI
test (`run_cli::save_figures_writes_crops_and_links_them_from_markdown`) on a new fixture,
`figure-page.png` (from `tools/make_fixtures.py`), copied to a name with a space and `ü`.
It fails on the old writer.

**Release (user):** shipped as v0.1.1: `Cargo.toml` version 0.1.1, merged from `dev` into
`main`, tagged on `main` (D-47).
