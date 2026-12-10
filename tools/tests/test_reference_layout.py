"""Unit tests for the pure parts of tools/reference_layout.py (no model needed)."""

import importlib.util
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parents[1]


def _load():
    spec = importlib.util.spec_from_file_location("reference_layout", TOOLS_DIR / "reference_layout.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_to_records_keeps_model_order_and_rounds() -> None:
    rl = _load()
    records = rl.to_records(
        scores=[0.912345, 0.5],
        labels=[22, 21],
        boxes=[[1.234, 2.345, 3.456, 4.567], [10, 20, 30, 40]],
        id2label={21: "table", 22: "text"},
    )
    assert records == [
        {"order": 1, "label": "text", "score": 0.9123, "bbox": [1.23, 2.35, 3.46, 4.57]},
        {"order": 2, "label": "table", "score": 0.5, "bbox": [10.0, 20.0, 30.0, 40.0]},
    ]
