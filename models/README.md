# models/

scry needs two models (about 2.1 GB together). They are not included in the package or in
the git repository. Download them once into this folder:

```
models/
  paddleocr-vl-1.8/     every file of https://huggingface.co/PaddlePaddle/PaddleOCR-VL-1.8
  pp-doclayoutv4/       every file of https://huggingface.co/PaddlePaddle/PP-DocLayoutV4_safetensors
```

`scry models where` prints the exact pinned revisions and destination folders, and
`scry models verify` checks every file's size and sha256 afterwards. For example, with the
Hugging Face CLI:

```bash
hf download PaddlePaddle/PaddleOCR-VL-1.8 --revision <rev> --local-dir models/paddleocr-vl-1.8
hf download PaddlePaddle/PP-DocLayoutV4_safetensors --revision <rev> --local-dir models/pp-doclayoutv4
```

scry looks for this folder in this order: `--models-dir <DIR>`, the `SCRY_MODELS_DIR`
environment variable, then `models/` next to the scry binary.

For developers: in the repository everything here except this README and `manifest.toml`
(file names, sizes, sha256 and pinned revisions) is git-ignored. Native libraries (PDFium)
are not downloaded by hand: the build fetches and bundles them (AGENTS.md §8a).
