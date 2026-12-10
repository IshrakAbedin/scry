"""Unit tests for the pure parts of tools/reference_recognize.py (no model needed)."""

import importlib.util
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parents[1]


def _load():
    spec = importlib.util.spec_from_file_location(
        "reference_recognize", TOOLS_DIR / "reference_recognize.py"
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_strip_eos_removes_only_a_trailing_eos() -> None:
    rr = _load()
    assert rr.strip_eos([5, 6, 2], eos_id=2) == [5, 6]
    assert rr.strip_eos([2, 6, 7], eos_id=2) == [2, 6, 7]
    assert rr.strip_eos([], eos_id=2) == []


def test_prompts_cover_the_region_tasks() -> None:
    rr = _load()
    assert rr.PROMPTS == {
        "ocr": "OCR:",
        "table": "Table Recognition:",
        "formula": "Formula Recognition:",
        "chart": "Chart Recognition:",
    }
