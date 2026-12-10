"""Reference layout boxes from the official PP-DocLayoutV4 model (transformers, CPU).

Usage (from the repo root):
    scripts/uv.sh run --group reference python tools/reference_layout.py <image> [<out.json>]
        [--model-dir models/pp-doclayoutv4] [--threshold 0.3]

Writes JSON: {"model", "threshold", "image": {...}, "regions": [{"order", "label", "score",
"bbox": [x1, y1, x2, y2]}]}. Regions are in the model's predicted reading order, which is the
order post_process_object_detection returns. This is the parity reference for spike S2/T4.4.
No post-filtering (NMS, containment) is applied, matching
`LayoutPostprocessOptions::default()` on the Rust side.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_MODEL_DIR = REPO_ROOT / "models" / "pp-doclayoutv4"
# PaddleOCR-VL-1.8's layout threshold; oar-ocr-vl uses the same default.
DEFAULT_THRESHOLD = 0.3


def to_records(scores, labels, boxes, id2label) -> list[dict]:
    """Turn post-processed tensors (as plain lists) into ordered JSON records."""
    return [
        {
            "order": order,
            "label": id2label[int(label)],
            "score": round(float(score), 4),
            "bbox": [round(float(v), 2) for v in box],
        }
        for order, (score, label, box) in enumerate(zip(scores, labels, boxes), start=1)
    ]


def run(image_path: Path, model_dir: Path, threshold: float) -> dict:
    import torch
    from PIL import Image
    from transformers import AutoImageProcessor, AutoModelForObjectDetection

    torch.manual_seed(0)
    model = AutoModelForObjectDetection.from_pretrained(model_dir).eval()
    processor = AutoImageProcessor.from_pretrained(model_dir)
    image = Image.open(image_path).convert("RGB")
    inputs = processor(images=image, return_tensors="pt")
    with torch.no_grad():
        outputs = model(**inputs)
    (result,) = processor.post_process_object_detection(
        outputs, threshold=threshold, target_sizes=[image.size[::-1]]
    )
    regions = to_records(
        result["scores"].tolist(),
        result["labels"].tolist(),
        result["boxes"].tolist(),
        model.config.id2label,
    )
    return {
        "model": model_dir.name,
        "threshold": threshold,
        "image": {"file": image_path.name, "width": image.width, "height": image.height},
        "regions": regions,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("image", type=Path)
    parser.add_argument("out", type=Path, nargs="?")
    parser.add_argument("--model-dir", type=Path, default=DEFAULT_MODEL_DIR)
    parser.add_argument("--threshold", type=float, default=DEFAULT_THRESHOLD)
    args = parser.parse_args()

    report = run(args.image, args.model_dir, args.threshold)
    text = json.dumps(report, indent=2) + "\n"
    if args.out:
        args.out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {args.out} ({len(report['regions'])} regions)")
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
