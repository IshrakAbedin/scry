"""Reference end-to-end pipeline: official models through transformers, scry-equivalent glue.

Usage (from the repo root):
    scripts/uv.sh run --group reference python tools/reference_pipeline.py <image> [<out.json>]
        [--layout-dir models/pp-doclayoutv4] [--recognizer-dir models/paddleocr-vl-1.8]
        [--max-new-tokens 4096]

Steps (DECISIONS.md D-33): PP-DocLayoutV4 at threshold 0.3 (tools/reference_layout.py), then
near-duplicate removal (a box is dropped when a more confident box has IoU >= 0.95 with it),
then scry's class-to-task table (D-26), crops covering each box in whole pixels (D-28), and
greedy PaddleOCR-VL-1.8 recognition per region (tools/reference_recognize.py). Writes JSON
with the regions in reading order and each region's raw decoded text (before task
post-processing). This is the parity reference for T5.7.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_LAYOUT_DIR = REPO_ROOT / "models" / "pp-doclayoutv4"
DEFAULT_RECOGNIZER_DIR = REPO_ROOT / "models" / "paddleocr-vl-1.8"
THRESHOLD = 0.3
DEDUPE_IOU = 0.95

VISUAL = {"image", "header_image", "footer_image", "seal"}


def task_for(label: str) -> str | None:
    """scry's class-to-task table (src/recognize/mod.rs, D-26)."""
    if label in VISUAL:
        return None
    if label == "table":
        return "table"
    if label == "chart":
        return "chart"
    if label in ("display_formula", "inline_formula"):
        return "formula"
    return "ocr"


def crop_box(bbox: list[float], width: int, height: int) -> tuple[int, int, int, int]:
    """Whole pixels covering the box, at least 1x1, inside the image (scry's `crop`)."""
    x1 = min(max(math.floor(bbox[0]), 0), width - 1)
    y1 = min(max(math.floor(bbox[1]), 0), height - 1)
    x2 = max(min(max(math.ceil(bbox[2]), 0), width), x1 + 1)
    y2 = max(min(max(math.ceil(bbox[3]), 0), height), y1 + 1)
    return x1, y1, x2, y2


def iou(a: list[float], b: list[float]) -> float:
    w = max(0.0, min(a[2], b[2]) - max(a[0], b[0]))
    h = max(0.0, min(a[3], b[3]) - max(a[1], b[1]))
    inter = w * h
    area = lambda r: (r[2] - r[0]) * (r[3] - r[1])  # noqa: E731
    union = area(a) + area(b) - inter
    return inter / union if union > 0 else 0.0


def dedupe(regions: list[dict], min_iou: float = DEDUPE_IOU) -> list[dict]:
    """Drop regions that a more confident region duplicates; keep reading order."""
    kept: list[dict] = []
    for region in sorted(regions, key=lambda r: -r["score"]):
        if all(iou(region["bbox"], k["bbox"]) < min_iou for k in kept):
            kept.append(region)
    return sorted(kept, key=lambda r: r["order"])


def run(image_path: Path, layout_dir: Path, recognizer_dir: Path, max_new_tokens: int) -> dict:
    import sys

    from PIL import Image

    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import reference_layout
    import reference_recognize

    layout = reference_layout.run(image_path, layout_dir, THRESHOLD)
    regions = dedupe(layout["regions"])
    image = Image.open(image_path).convert("RGB")
    model, processor = reference_recognize.load(recognizer_dir)
    out = []
    for region in regions:
        task = task_for(region["label"])
        text = None
        if task is not None:
            crop = image.crop(crop_box(region["bbox"], image.width, image.height))
            _, text = reference_recognize.recognize(model, processor, crop, task, max_new_tokens)
            print(f"region {region['order']} {region['label']}: {len(text)} chars", flush=True)
        out.append({**region, "task": task, "text": text})
    return {
        "layout_model": layout_dir.name,
        "recognizer_model": recognizer_dir.name,
        "image": layout["image"],
        "threshold": THRESHOLD,
        "dedupe_iou": DEDUPE_IOU,
        "regions": out,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("image", type=Path)
    parser.add_argument("out", type=Path, nargs="?")
    parser.add_argument("--layout-dir", type=Path, default=DEFAULT_LAYOUT_DIR)
    parser.add_argument("--recognizer-dir", type=Path, default=DEFAULT_RECOGNIZER_DIR)
    parser.add_argument("--max-new-tokens", type=int, default=4096)
    args = parser.parse_args()

    report = run(args.image, args.layout_dir, args.recognizer_dir, args.max_new_tokens)
    text = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    if args.out:
        args.out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {args.out} ({len(report['regions'])} regions)")
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
