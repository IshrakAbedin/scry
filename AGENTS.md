# AGENTS.md — scry

`scry` is a local, offline document OCR command-line tool written in Rust. It runs the
**PaddleOCR-VL-1.8** pipeline (PP-DocLayoutV4 layout detection, then the PaddleOCR-VL 0.9B
recognizer), entirely in native Rust (Candle) on images and PDFs. It uses the GPU automatically when one is available and
falls back to the CPU otherwise. Its terminal output is polished and informative, in the
style of the Claude Code CLI.

Read these before doing anything else:

| File | Purpose |
|---|---|
| `docs/SPEC.md` | What we are building: CLI contract, architecture, outputs, UI |
| `docs/MILESTONES.md` | Milestone goals and exit criteria |
| `docs/TASKS.md` | **Task board: the single source of truth for progress** |
| `docs/DECISIONS.md` | Architecture decision log (append-only) |
| `models/README.md` | Which model files are needed and where they go |

---

## 1. The repository is the source of truth

- At the start of **every** session, read `docs/TASKS.md`, then run `git status` and
  `git log --oneline -15`. Do not rely on chat history or memory for project state.
- **All development happens on the `dev` branch** (D-47). Check that `dev` is checked out
  before changing anything; if not, switch to it (`git switch dev`). Never commit to
  `main` directly: `main` holds releases and receives merges from `dev` only when the user
  asks for a release.
- If `docs/TASKS.md` and the code disagree, trust the code and the git history. Fix
  `TASKS.md` in a separate commit that explains the discrepancy.
- Work on **one task at a time**. Take the first `todo` task whose dependencies are `done`,
  unless the user names a different one.
- Never mark a task `done` until its acceptance criteria are met and verified (see §4).
- When you make a non-trivial design choice, append an entry to `docs/DECISIONS.md`.

## 2. Workspace boundary: hard rules

- **Only create, modify or delete files inside this repository folder.** Do not touch
  anything outside it: home directory dotfiles, global configs, `/usr`, `/etc`, shell
  profiles, global git config, or other projects.
- Do not install anything globally. No `cargo install`, `pip install`, `pipx`, `brew`,
  `apt`, `npm -g`, `uv tool install`, or `rustup component add`. If a global tool seems
  necessary, stop and ask the user.
- **Prerequisites are already installed on the system:** `rustup`/`cargo` (stable) and
  `uv`. Use them, and never install, upgrade or reconfigure them.
- Accepted exceptions, which are tool-managed caches and not edited by you:
  - Cargo's registry/download cache (`~/.cargo/registry`, `~/.cargo/git`)
  - The rustup toolchain the user already has installed
- Build-time native downloads (PDFium, D-8) must be cached **inside the repo**: our own
  `build.rs` uses `.cache/native/` (set through `.cargo/config.toml`). It is git-ignored.
- Python tooling must stay inside the repo. See §6 for the containment settings, which must
  be verified (task T0.4).
- Run every command from the **repository root** unless a task says otherwise.
- **Never download model weights or large binaries yourself** (see §7).

## 3. Test-driven development (mandatory)

Every behavioural change follows red, then green, then refactor:

1. **Red:** write or extend a test that captures the acceptance criterion. Run it and
   **confirm it fails for the expected reason**. Quote the failure line in your session notes.
2. **Green:** write the minimum code needed to pass.
3. **Refactor:** clean up while keeping all tests green.
4. Run the full verification gate (§4).

Rules:

- No production code without a failing test that requires it. Pure scaffolding (empty
  modules, `Cargo.toml` created by `cargo init`) is exempt.
- Bug fixes start with a regression test that reproduces the bug.
- Tests must be deterministic: no network access, no wall-clock dependence, no reliance on
  a GPU being present (except tests that are explicitly gated).
- Test levels:
  - **Unit tests** go next to the code (`#[cfg(test)] mod tests`).
  - **Integration and CLI tests** go in `tests/` and use `assert_cmd` + `predicates`.
  - **Snapshot tests** for terminal output and Markdown/JSON output use `insta`. Review new
    snapshots deliberately. Never bulk-accept them without reading them.
  - **Model tests** need real weights. Gate them with `#[ignore]` **and** the env var
    `SCRY_MODEL_TESTS=1`. Run them with `SCRY_MODEL_TESTS=1 cargo test --release -- --ignored` (release: Candle
    is far too slow in debug builds).
  - **GPU tests** are also gated, with `SCRY_GPU_TESTS=1`.
- Fixtures live in `tests/fixtures/`, are small (each file under 500 KB), and are produced
  by scripts in `tools/` so they can be regenerated. Commit both the script and the output.

## 4. Verification gate and git

Before each commit, run from the repo root:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

The gate uses default features: the CPU build (with Metal on macOS). The `cuda` build needs
the CUDA toolkit and an nvcc-supported host compiler, so it is a separate, opt-in step
(D-40). On a machine that can build it, also run
`SCRY_GPU_TESTS=1 scripts/check.sh` (`SCRY_GPU_FEATURES` overrides the features).

When the task touched model code and the weights are present, also run:

```bash
SCRY_MODEL_TESTS=1 cargo test --release -- --ignored
```

When `tools/` changed, also run `scripts/uv.sh run pytest tools/tests` (once that test
directory exists).

Commit rules:

- **One commit per verified task step.** Commit only when the gate passes.
- Message format: `T<milestone>.<n>: <imperative summary>`, then a body listing what was
  verified. Example: `T3.2: detect PDF text layer per page`.
- Update `docs/TASKS.md` (status and notes) **in the same commit** as the work.
- Never use `--no-verify`, never force-push, never rewrite pushed history, and never commit
  secrets, model weights, `.venv/`, or `target/`.
- Commit on `dev` (§1). Do not push unless the user asks you to, and then push only the
  branch (and tag) they asked for.
- CI (`.github/workflows/ci.yml`): pushes to `dev` and pull requests run **only the gate**
  on every platform. Packaging runs only for `main`, `v*` tags and manual runs.
- If the gate fails and you cannot fix it within the task's scope, do not commit. Mark the
  task `blocked` in `TASKS.md` with the reason, and tell the user.

## 5. Rust dependencies: command line only

- **Add, remove and upgrade dependencies only with cargo commands.** Never hand-edit
  `[dependencies]`, `[dev-dependencies]` or `[build-dependencies]` in `Cargo.toml`. This
  makes sure the latest compatible versions are resolved.
  ```bash
  cargo add clap --features derive
  cargo add --dev assert_cmd predicates insta tempfile
  cargo remove some-crate
  cargo update -p some-crate
  ```
- Hand-editing `Cargo.toml` is allowed only for sections cargo has no command for:
  `[package]` metadata, `[features]`, `[profile.*]`, `[lints]`, and `[[bin]]`/`[[test]]`
  targets.
- Commit `Cargo.lock`.
- Before adding a crate, check whether an existing dependency already covers the need.
  Record why each new **major** dependency was added in `docs/DECISIONS.md`.
- Rust edition 2024 and the stable toolchain.

## 6. Python helper tooling (uv, fully contained)

A separate uv project, `tools/`, sits alongside the Rust crate. Use it for anything where
Python helps: generating test fixtures, comparing
outputs against the reference Python pipeline, one-off analysis, and benchmark plotting.
It is independent of the Rust build, and **the shipped binary never depends on Python.**

- The Python project lives in `tools/`, with manifest `tools/pyproject.toml` and lockfile
  `tools/uv.lock`. **Both are committed.**
- The virtualenv is `tools/.venv/` and is git-ignored.
- **Always call uv through `scripts/uv.sh` (or `scripts/uv.ps1` on Windows), never through
  bare `uv`.** The wrapper sets
  `UV_CACHE_DIR`, `UV_PYTHON_INSTALL_DIR` and related variables to `.uv/` inside the repo
  (git-ignored), and targets the `tools/` project. Running `scripts/uv.sh cache dir` and
  `scripts/uv.sh python dir` must print paths inside the repo; task T0.4 checks this.
- Add packages with the command line: `scripts/uv.sh add <pkg>` (or `--dev`).
  Never use `pip`, and never hand-edit dependency lists.
- Run scripts with `scripts/uv.sh run python tools/<script>.py ...`.
- Use only uv-managed Python (`python-preference = "only-managed"` in `tools/uv.toml`),
  never the system Python.

## 7. Models and large downloads

- **You must not download model weights, or any other large artefact, by hand** (curl, wget,
  `hf download`, browser instructions you carry out yourself).
- Allowed automatic fetches:
  - Package managers fetching crates and Python packages.
  - **Native runtime libraries fetched by the build** through our `build.rs`. Each must use a pinned version, verify a
    sha256, and write into `.cache/` inside the repo. See §8a.
- When a task needs such a file, stop and tell the user:
  1. what file is needed and why,
  2. the source (Hugging Face repo or release page),
  3. the exact destination path inside the repo (`models/...` or `vendor/...`),
  4. the expected approximate size, and the checksum if it is known.

  Then mark the task `blocked: waiting for <file>` in `TASKS.md`.
- `models/` and `vendor/` contents are git-ignored. Only `models/README.md` and
  `models/manifest.toml` (file names, sources, sha256) are committed.
- Code must find model paths through, in this order: a CLI flag, the env var
  `SCRY_MODELS_DIR`, and finally `./models` next to the binary. Missing files must produce
  a clear, actionable error that says what to download and where to put it, never a panic.

## 8a. Cross-platform and native libraries

`scry` must build and run on **Windows x86_64, Linux x86_64 and aarch64, and macOS arm64**.

- **Models run in native Rust** (Candle, through `oar-ocr-vl`; D-9). Do not add ONNX
  Runtime or any other inference runtime without the user's approval.
- **Native libraries are never a manual install.** Prefer static linking. Otherwise use a
  pinned prebuilt library fetched by `build.rs` (sha256-checked, cached in `.cache/native/`)
  and bundled next to the binary, as for **PDFium** (D-8). Never rely on a system-wide
  install or require the user to set library-path env vars. With newer Cargo build-dir
  layouts, test executables do not sit next to the copied libraries; resolve them by
  explicit path (see `ingest::pdfium::bind`), not with env hacks.
- Enable accelerator features **per target** so that every platform links. Use command-line
  adds only, for example:
  `cargo add oar-ocr-vl --target 'cfg(any(windows, target_os = "linux"))' --features cuda`,
  or `cargo add oar-ocr-vl --target 'cfg(target_os = "macos")' --features metal`.
  Spike S4 settles the exact feature matrix and records it in DECISIONS.md.
- **Not bundled:** the NVIDIA driver and the CUDA/cuDNN runtime. They are large and licensed
  separately. When they are missing, `--device auto` quietly uses the CPU, and `scry doctor`
  explains what to install for GPU support.
- Portable code rules: use `std::path`/`PathBuf` everywhere (no hard-coded `/` or `\`);
  test non-ASCII and space-containing paths; use no Unix-only APIs without a `cfg` gate and
  a Windows equivalent; write text output with `\n`, documenting the choice; and gate
  platform-specific tests with `#[cfg(...)]`.
- Developer scripts come in pairs: `scripts/*.sh` (bash) **and** `scripts/*.ps1`
  (PowerShell), and they must behave the same way.

## 8. Architecture and code conventions

The layering is strict. The core library **never prints**: it reports progress through an
event channel, and only the CLI layer renders output.

```
src/
  main.rs          thin: parse args, build App, run, map errors to exit codes
  cli/             clap definitions, argument validation
  ui/              rendering of progress events (TTY rich mode, plain mode, JSON-lines mode)
  device/          GPU/CPU detection and selection (auto | gpu | cpu)
  ingest/          inputs: image decoding, PDF via PDFium, text-layer detection, page ranges
  layout/          PP-DocLayoutV4 behind the `LayoutDetector` trait (backend: oar-ocr-vl / candle)
  recognize/       PaddleOCR-VL behind the `Recognizer` trait (backend: oar-ocr-vl / candle)
  pipeline/        orchestration: page -> layout -> crops -> recognize -> assemble
  output/          Markdown, JSON, and plain-text writers
  models/          locating and verifying model files (manifest + sha256)
  error.rs         library error types (thiserror)
  lib.rs
```

- Use `thiserror` in the library and `anyhow` only in `main.rs`/`cli`.
- No `unwrap()`/`expect()` in library code, except in tests or for invariants documented
  with a comment.
- Use `tracing` for diagnostics (`-v`/`-vv`). Logs go to stderr and never mix with
  document output on stdout.
- Pure logic (device selection, page-range parsing, reading-order sorting, output
  formatting) must be testable without models.
- Hide every model backend behind a trait (`LayoutDetector`, `Recognizer`) so tests can use
  fakes and backends can be swapped.

## 9. When unsure or blocked

- If a spec point is ambiguous, ask the user rather than guessing. When a reasonable
  default exists, record it in `docs/DECISIONS.md` and continue.
- If a spike (milestone M1) disproves an assumption in `SPEC.md`, stop. Write down the
  finding, propose a spec change, and wait for the user's approval before rewriting later
  tasks.

## 10. End of session checklist

- [ ] `git status` is clean, or the remaining changes are explained to the user
- [ ] `docs/TASKS.md` reflects reality (status, notes, blockers)
- [ ] Any downloads the user needs to do have been clearly listed
- [ ] The next task to pick up has been named
