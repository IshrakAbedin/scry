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


# --- T3.1: ingest fixtures -------------------------------------------------------------

EXPECTED_INGEST_FIXTURES = {
    "marker.png", "marker.bmp", "marker.webp", "marker-exif6.jpg", "multipage-3.tiff",
    "text-3page.pdf", "scanned-1page.pdf", "corrupt.png", "truncated.jpg", "corrupt.pdf",
    "empty.png", "empty.pdf", "notes.txt",
}


def test_registry_covers_every_ingest_fixture() -> None:
    mf = _load()
    assert EXPECTED_INGEST_FIXTURES <= set(mf.FIXTURES)


def test_every_registered_fixture_is_deterministic_and_small() -> None:
    mf = _load()
    for name, build in mf.FIXTURES.items():
        first, second = build(), build()
        assert first == second, f"{name} is not deterministic"
        assert len(first) < 500 * 1024, f"{name} is {len(first)} bytes"


def _image(data: bytes):
    import io

    from PIL import Image

    return Image.open(io.BytesIO(data))


def test_marker_images_decode_to_the_same_displayed_picture() -> None:
    from PIL import ImageOps

    mf = _load()
    for name in ["marker.png", "marker.bmp", "marker.webp", "marker-exif6.jpg"]:
        img = ImageOps.exif_transpose(_image(mf.FIXTURES[name]())).convert("RGB")
        assert img.size == mf.MARKER_SIZE, name
        # Red block in the displayed top-left corner, white elsewhere (JPEG: tolerance).
        r, g, b = img.getpixel((5, 5))
        assert r > 200 and g < 60 and b < 60, (name, (r, g, b))
        assert min(img.getpixel((mf.MARKER_SIZE[0] - 5, mf.MARKER_SIZE[1] - 5))) > 200, name


def test_exif_jpeg_is_stored_rotated_with_orientation_6() -> None:
    mf = _load()
    img = _image(mf.FIXTURES["marker-exif6.jpg"]())
    assert img.getexif().get(0x0112) == 6
    assert img.size == (mf.MARKER_SIZE[1], mf.MARKER_SIZE[0]), "pixels are stored rotated"


def test_tiff_has_three_distinct_pages() -> None:
    mf = _load()
    img = _image(mf.FIXTURES["multipage-3.tiff"]())
    assert img.n_frames == 3
    shades = []
    for frame in range(3):
        img.seek(frame)
        shades.append(img.convert("L").getpixel((1, 1)))
    assert len(set(shades)) == 3, shades


def test_multi_page_text_pdf_has_one_phrase_per_page() -> None:
    mf = _load()
    data = mf.FIXTURES["text-3page.pdf"]()
    assert b"/Count 3" in data
    for n in (1, 2, 3):
        assert f"(Page {n} of 3)".encode() in data


def test_scanned_pdf_has_an_image_and_no_text_layer() -> None:
    mf = _load()
    data = mf.FIXTURES["scanned-1page.pdf"]()
    assert b"/Subtype /Image" in data
    assert b"BT" not in data and b"/Font" not in data


def test_broken_inputs_are_broken() -> None:
    import pytest

    mf = _load()
    for name in ["corrupt.png", "truncated.jpg"]:
        with pytest.raises(Exception):
            _image(mf.FIXTURES[name]()).load()
    assert mf.FIXTURES["corrupt.pdf"]().startswith(b"%PDF")
    assert b"%%EOF" not in mf.FIXTURES["corrupt.pdf"]()
    assert mf.FIXTURES["empty.png"]() == b"" == mf.FIXTURES["empty.pdf"]()


def test_figure_page_has_text_and_a_picture() -> None:
    """figure-page.png (D-48): a text page with one photo-like picture, for --save-figures."""
    mf = _load()
    img = _image(mf.FIXTURES["figure-page.png"]())
    assert img.mode == "RGB" and img.size == mf.LAYOUT_PAGE_SIZE
    left, top, right, bottom = mf.FIGURE_BOX
    picture = img.crop(mf.FIGURE_BOX)
    # Many colours inside the picture; the page around it is black text on white.
    assert len(picture.getcolors(maxcolors=1 << 16) or []) > 100
    assert img.getpixel((left - 10, top - 10)) == (255, 255, 255)
