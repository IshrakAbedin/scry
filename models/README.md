# models/

Model files are **not** committed; everything in this folder except this README and
`manifest.toml` is git-ignored. They are downloaded by the user, not by the agent.

Expected layout (exact files and checksums go in `manifest.toml` once spikes S2/S3 confirm them):

```
models/
  paddleocr-vl-1.6/          # HF: PaddlePaddle/PaddleOCR-VL-1.6 (all repo files, ~1.93 GB)
  pp-doclayoutv3-src/        # HF: PaddlePaddle/PP-DocLayoutV3_safetensors (all repo files, ~133 MB; input to ONNX export)
  pp-doclayoutv3.onnx        # generated: scripts/uv.sh run python tools/export_layout_onnx.py
```

Run `scry models where` (once implemented) to get exact download instructions.

Native libraries (ONNX Runtime, PDFium) are **not** downloaded by hand: the build fetches
and bundles them automatically (see AGENTS.md §8a).
