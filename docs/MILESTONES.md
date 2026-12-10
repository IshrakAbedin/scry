# Milestones

Each milestone ends in a working, tested, committed state. Do not start a milestone until the
previous milestone's exit criteria are met, unless `TASKS.md` explicitly marks its tasks as
parallelisable.

| ID | Name | Goal | Exit criteria |
|---|---|---|---|
| M0 | Bootstrap | Repo, toolchains and guardrails in place | `cargo test` passes on an empty crate; the uv project is contained (cache and Python inside the repo); `.cargo/config.toml` points native build downloads at `.cache/`; `.gitignore` covers venv, target, models and `.cache/`; the first commit is made |
| M1 | Spikes (de-risk) | Prove every risky integration works in isolation before building on it | S1–S4 each have a passing (gated) test or a written finding in `DECISIONS.md`, plus a go/no-go per spike. Any spec changes are approved by the user |
| M2 | Core skeleton | CLI, domain types, errors, device selection and event bus, with no models | `scry --help`, `scry doctor` (with probes stubbed or real) and argument parsing all work and are tested; device selection is fully unit-tested |
| M3 | Ingest | Images and PDFs to page images, plus the text layer | All supported formats load from fixtures; page ranges work; corrupt files give clean errors; text-layer detection is tested |
| M4 | Layout | PP-DocLayoutV4 in native Rust (Candle), at parity with the Python reference | Gated model tests reach IoU ≥ 0.95 parity on the fixtures; the mapping to domain regions is unit-tested without the model |
| M5 | Recognition + assembly | End-to-end parsing to md, json and txt | Running `scry fixture.pdf` produces correct Markdown/JSON (snapshot tests plus gated parity tests); the JSON schema is documented |
| M6 | Terminal UI | Rich, plain and JSON-lines progress renderers | Snapshot tests for all three modes; narrow-terminal and NO_COLOR behaviour tested; summary table and error boxes done |
| M7 | GPU path + performance | Seamless auto/gpu/cpu with real CUDA; batching | Gated GPU tests pass; the CPU-only machine scenario is verified; `BENCHMARKS.md` is filled in |
| M8 | Release | Packaging, docs, polish | Release build script; README with install and model setup; `scry models where` gives exact download instructions; v0.1.0 tag (only on the user's request) |
