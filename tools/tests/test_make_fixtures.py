"""Tests for tools/make_fixtures.py (deterministic, small fixture files)."""

import importlib.util
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parents[1]


def _load():
    spec = importlib.util.spec_from_file_location("make_fixtures", TOOLS_DIR / "make_fixtures.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_text_pdf_is_valid_small_and_deterministic(tmp_path: Path) -> None:
    mf = _load()
    a = mf.write_text_pdf(tmp_path / "a.pdf")
    b = mf.write_text_pdf(tmp_path / "b.pdf")
    data = a.read_bytes()
    assert data.startswith(b"%PDF-1.")
    assert data.rstrip().endswith(b"%%EOF")
    assert len(data) < 500 * 1024
    assert data == b.read_bytes()


def test_text_pdf_xref_offsets_point_at_objects(tmp_path: Path) -> None:
    mf = _load()
    data = mf.write_text_pdf(tmp_path / "t.pdf").read_bytes()
    startxref = int(data.rsplit(b"startxref", 1)[1].split()[0])
    xref = data[startxref:].split(b"trailer", 1)[0].splitlines()
    assert xref[0] == b"xref"
    count = int(xref[1].split()[1])
    for obj_num, line in enumerate(xref[3 : 2 + count], start=1):
        offset = int(line.split()[0])
        assert data[offset:].startswith(f"{obj_num} 0 obj".encode())


def test_text_pdf_contains_expected_phrase(tmp_path: Path) -> None:
    mf = _load()
    data = mf.write_text_pdf(tmp_path / "t.pdf").read_bytes()
    assert mf.TEXT_PDF_PHRASE.encode() in data


def test_layout_page_png_is_small_deterministic_rgb(tmp_path: Path) -> None:
    from PIL import Image

    mf = _load()
    a = mf.write_layout_page_png(tmp_path / "a.png")
    b = mf.write_layout_page_png(tmp_path / "b.png")
    assert a.read_bytes() == b.read_bytes()
    assert a.stat().st_size < 500 * 1024
    with Image.open(a) as img:
        assert img.mode == "RGB"
        assert img.size == (mf.LAYOUT_PAGE_SIZE)


def test_region_crops_match_reference_boxes(tmp_path: Path) -> None:
    from PIL import Image

    mf = _load()
    for name, box in mf.REGION_CROPS.items():
        path = mf.write_region_crop(tmp_path / f"{name}.png", box)
        with Image.open(path) as img:
            assert img.mode == "RGB"
            assert img.size == (box[2] - box[0], box[3] - box[1])
        assert path.stat().st_size < 500 * 1024
    assert set(mf.REGION_CROPS) == {"crop-text", "crop-table"}
