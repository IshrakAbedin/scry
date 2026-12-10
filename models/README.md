# models/

Model files are **not** committed; everything in this folder except this README and
`manifest.toml` is git-ignored. They are downloaded by the user, not by the agent.

Expected layout (exact files and checksums go in `manifest.toml` once spikes S2/S3 confirm them):

```
models/
  paddleocr-vl-1.8/          # HF: PaddlePaddle/PaddleOCR-VL-1.8 (all repo files, ~1.93 GB)
  pp-doclayoutv4/            # HF: PaddlePaddle/PP-DocLayoutV4_safetensors (all repo files, ~138 MB)
```

Run `scry models where` (once implemented) to get exact download instructions.

Native libraries (PDFium) are **not** downloaded by hand: the build fetches
and bundles them automatically (see AGENTS.md §8a).
