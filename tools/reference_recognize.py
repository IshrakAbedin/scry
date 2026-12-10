"""Reference recognition from the official PaddleOCR-VL-1.8 model (transformers, CPU, greedy).

Usage (from the repo root):
    scripts/uv.sh run --group reference python tools/reference_recognize.py <image> <task> [<out.json>]
        [--model-dir models/paddleocr-vl-1.8] [--max-new-tokens 512]

<task> is one of: ocr, table, formula, chart. Follows the model card's Transformers usage
(the same prompts and max_pixels) with greedy decoding. Writes JSON with the generated token
ids (without the trailing EOS) and the decoded text (special tokens skipped, before any task
post-processing). This is the parity reference for spike S3/T5.2.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_MODEL_DIR = REPO_ROOT / "models" / "paddleocr-vl-1.8"

PROMPTS = {
    "ocr": "OCR:",
    "table": "Table Recognition:",
    "formula": "Formula Recognition:",
    "chart": "Chart Recognition:",
}
# The model card uses 1280 * 28 * 28 max pixels for all non-spotting tasks.
MAX_PIXELS = 1280 * 28 * 28


def strip_eos(ids: list[int], eos_id: int) -> list[int]:
    return ids[:-1] if ids[-1:] == [eos_id] else ids


def load(model_dir: Path):
    """Load the model and processor once (float32, CPU, eval mode)."""
    import torch
    from transformers import AutoModelForImageTextToText, AutoProcessor

    torch.manual_seed(0)
    model = AutoModelForImageTextToText.from_pretrained(model_dir, dtype=torch.float32).eval()
    return model, AutoProcessor.from_pretrained(model_dir)


def recognize(model, processor, image, task: str, max_new_tokens: int) -> tuple[list[int], str]:
    """Greedy-decode one PIL image with the task prompt; returns (token ids, raw text)."""
    import torch

    messages = [
        {
            "role": "user",
            "content": [
                {"type": "image", "image": image},
                {"type": "text", "text": PROMPTS[task]},
            ],
        }
    ]
    inputs = processor.apply_chat_template(
        messages,
        add_generation_prompt=True,
        tokenize=True,
        return_dict=True,
        return_tensors="pt",
        processor_kwargs={
            "images_kwargs": {
                "size": {
                    "shortest_edge": processor.image_processor.size["shortest_edge"],
                    "longest_edge": MAX_PIXELS,
                }
            }
        },
    )
    with torch.no_grad():
        outputs = model.generate(**inputs, max_new_tokens=max_new_tokens, do_sample=False)
    ids = strip_eos(
        outputs[0, inputs["input_ids"].shape[-1] :].tolist(), processor.tokenizer.eos_token_id
    )
    return ids, processor.decode(ids, skip_special_tokens=True)


def run(image_path: Path, task: str, model_dir: Path, max_new_tokens: int) -> dict:
    from PIL import Image

    model, processor = load(model_dir)
    image = Image.open(image_path).convert("RGB")
    ids, text = recognize(model, processor, image, task, max_new_tokens)
    return {
        "model": model_dir.name,
        "task": task,
        "image": image_path.name,
        "tokens": ids,
        "text": text,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("image", type=Path)
    parser.add_argument("task", choices=sorted(PROMPTS))
    parser.add_argument("out", type=Path, nargs="?")
    parser.add_argument("--model-dir", type=Path, default=DEFAULT_MODEL_DIR)
    parser.add_argument("--max-new-tokens", type=int, default=512)
    args = parser.parse_args()

    report = run(args.image, args.task, args.model_dir, args.max_new_tokens)
    text = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    if args.out:
        args.out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {args.out} ({len(report['tokens'])} tokens)")
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
