# Benchmarks

Measured, not gated (SPEC §6). Reproduce with the release binary and `--progress json`. The
`step_finished` events give each step's time:

```bash
cargo build --release
./target/release/scry tests/fixtures/layout-page.png --models-dir models --progress json 2> run.jsonl > /dev/null
```

Models load lazily, on the first page that needs them. So a single page's **layout** time
includes loading PP-DocLayoutV4 (about 3 s), and its **recognize** time includes loading
PaddleOCR-VL-1.8 (about 25 s). Later pages of the same run do not pay this.

## CPU (2026-12-10)

Machine: Intel Core i7-8750H (6 cores, 12 threads, 2018 laptop), 16 GB RAM, Windows 11.
scry 0.1.0, release build, `--device cpu` (the GPU, a GTX 1060, is below the 8.0 minimum;
D-12). Recognition batch size 1 (D-41).

| Input | Pages | Regions (recognised) | Layout | Recognize | Total | Pages/s |
|---|---|---|---|---|---|---|
| `layout-page.png` (1100×1400) | 1 | 7 (6) | 5.0 s | 90.2 s | 95.2 s | 0.011 |
| `scanned-1page.pdf` (200 dpi) | 1 | 7 | 2.7 s | 134.0 s | 136.7 s | 0.007 |
| `text-3page.pdf` (text layer, no models) | 3 | 3 | – | – | 0.02 s | ~140 |

Other measurements:
- Recognition dominates CPU time. A table region alone takes most of `layout-page.png`'s
  recognition time.
- Batched recognition does not help on the CPU: batch 4 took 76.1 s against 73.0 s for
  batch 1 on `layout-page.png`, in the T7.3 parity test with the models already loaded
  (D-41).
- PDFs with a usable text layer skip the models entirely (`--ocr auto`). They are several
  orders of magnitude faster.

## GPU

Not measured yet. GPU builds (`--features cuda`, D-40) need an NVIDIA GPU with compute
capability 8.0 or newer. Fill in the same table here, with batch sizes 1 and 4, and revisit
the GPU default batch size in `cli::run::recognition_batch_size`.
