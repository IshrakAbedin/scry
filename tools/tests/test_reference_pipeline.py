"""Pure parts of tools/reference_pipeline.py (no models): T5.7, D-33."""

from __future__ import annotations

import importlib.util
from pathlib import Path

TOOLS = Path(__file__).resolve().parents[1]


def _load():
    spec = importlib.util.spec_from_file_location("reference_pipeline", TOOLS / "reference_pipeline.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_task_mapping_matches_scry() -> None:
    rp = _load()
    assert rp.task_for("table") == "table"
    assert rp.task_for("chart") == "chart"
    assert rp.task_for("display_formula") == "formula"
    assert rp.task_for("inline_formula") == "formula"
    assert rp.task_for("formula_number") == "ocr"
    for visual in ["image", "header_image", "footer_image", "seal"]:
        assert rp.task_for(visual) is None
    assert rp.task_for("paragraph_title") == "ocr"
    assert rp.task_for("number") == "ocr"


def test_crop_box_covers_the_box_in_whole_pixels() -> None:
    rp = _load()
    assert rp.crop_box([10.5, 30.2, 100.0, 50.0], 120, 80) == (10, 30, 100, 50)
    assert rp.crop_box([-3.0, -1.0, 130.7, 90.0], 120, 80) == (0, 0, 120, 80)
    assert rp.crop_box([5.0, 5.0, 5.0, 5.0], 120, 80) == (5, 5, 6, 6), "at least 1x1"


def test_dedupe_keeps_the_most_confident_of_near_identical_boxes_in_reading_order() -> None:
    rp = _load()
    regions = [
        {"order": 1, "label": "paragraph_title", "score": 0.83, "bbox": [76.65, 73.9, 674.2, 110.66]},
        {"order": 2, "label": "doc_title", "score": 0.35, "bbox": [76.65, 73.9, 674.2, 110.66]},
        {"order": 3, "label": "text", "score": 0.99, "bbox": [74.0, 150.0, 687.0, 293.0]},
    ]
    kept = rp.dedupe(regions, min_iou=0.95)
    assert [r["order"] for r in kept] == [1, 3]


def test_dedupe_keeps_overlapping_but_different_boxes() -> None:
    rp = _load()
    regions = [
        {"order": 1, "label": "text", "score": 0.9, "bbox": [0, 0, 100, 100]},
        {"order": 2, "label": "text", "score": 0.8, "bbox": [0, 0, 100, 80]},
    ]
    assert len(rp.dedupe(regions, min_iou=0.95)) == 2
