"""Generate small, deterministic test fixtures into tests/fixtures/.

Usage (from the repo root):
    scripts/uv.sh run python tools/make_fixtures.py

The PDF is written by hand (no third-party PDF library) so that output bytes are fully
deterministic: no timestamps, no random IDs.
"""

from __future__ import annotations

import io
import zlib
from pathlib import Path
from typing import Callable

REPO_ROOT = Path(__file__).resolve().parents[1]
FIXTURES_DIR = REPO_ROOT / "tests" / "fixtures"

TEXT_PDF_NAME = "text-1page.pdf"
TEXT_PDF_PHRASE = "Hello scry 12345"
# US Letter in PDF points (1/72 inch).
PAGE_WIDTH_PT = 612
PAGE_HEIGHT_PT = 792


def build_text_pdf() -> bytes:
    """Return a one-page PDF (US Letter) with one line of Helvetica text and a filled box."""
    content = (
        "BT /F1 36 Tf 72 700 Td ({}) Tj ET\n"
        "0 0 0 rg 72 500 200 100 re f\n"
    ).format(TEXT_PDF_PHRASE).encode("ascii")

    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        (
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] "
            "/Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>"
        )
        .format(PAGE_WIDTH_PT, PAGE_HEIGHT_PT)
        .encode("ascii"),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        b"<< /Length " + str(len(content)).encode("ascii") + b" >>\nstream\n" + content + b"endstream",
    ]

    return _pdf_bytes(objects)


def _stream(data: bytes, extra: bytes = b"") -> bytes:
    return b"<< /Length " + str(len(data)).encode("ascii") + extra + b" >>\nstream\n" + data + b"\nendstream"


def _pdf_bytes(objects: list[bytes]) -> bytes:
    """Serialise numbered objects (1-based, object 1 is the catalog) with a correct xref."""
    out = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, body in enumerate(objects, start=1):
        offsets.append(len(out))
        out += f"{number} 0 obj\n".encode("ascii") + body + b"\nendobj\n"

    xref_at = len(out)
    out += f"xref\n0 {len(objects) + 1}\n".encode("ascii")
    out += b"0000000000 65535 f \n"
    for offset in offsets:
        out += f"{offset:010d} 00000 n \n".encode("ascii")
    out += f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\n".encode("ascii")
    out += f"startxref\n{xref_at}\n%%EOF\n".encode("ascii")
    return bytes(out)


def write_text_pdf(path: Path) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(build_text_pdf())
    return path


LAYOUT_PAGE_NAME = "layout-page.png"
# US Letter at 100 dpi.
LAYOUT_PAGE_SIZE = (850, 1100)
_PARAGRAPH_WORDS = (
    "the quick brown fox jumps over a lazy dog while scry reads every page of the "
    "document and turns layout regions into structured text in reading order"
).split()


def _paragraph_lines(seed: int, count: int, width_chars: int) -> list[str]:
    """Deterministic pseudo-text: rotate a fixed word list (no RNG)."""
    words = _PARAGRAPH_WORDS[seed:] + _PARAGRAPH_WORDS[:seed]
    lines, line, i = [], "", 0
    while len(lines) < count:
        word = words[i % len(words)]
        i += 1
        if len(line) + len(word) + 1 > width_chars:
            lines.append(line)
            line = word
        else:
            line = f"{line} {word}".strip()
    lines[0] = lines[0].capitalize()
    lines[-1] = lines[-1] + "."
    return lines


def build_layout_page():
    """A synthetic one-column page: title, heading, paragraphs, a ruled table, page number."""
    from PIL import Image, ImageDraw, ImageFont

    img = Image.new("RGB", LAYOUT_PAGE_SIZE, "white")
    draw = ImageDraw.Draw(img)
    title_font = ImageFont.load_default(size=34)
    heading_font = ImageFont.load_default(size=22)
    body_font = ImageFont.load_default(size=16)
    left = 80

    draw.text((left, 70), "Quarterly Report on Document Parsing", font=title_font, fill="black")
    y = 150
    for seed in (0, 7):
        for line in _paragraph_lines(seed, 6, 82):
            draw.text((left, y), line, font=body_font, fill="black")
            y += 24
        y += 22

    draw.text((left, y), "1. Results by quarter", font=heading_font, fill="black")
    y += 46

    rows = [("Quarter", "Pages", "Accuracy", "Seconds")] + [
        (f"Q{q}", str(1200 + 150 * q), f"{96 + q * 0.5:.1f}%", f"{3.2 - 0.3 * q:.1f}")
        for q in range(1, 5)
    ]
    col_w, row_h = 170, 36
    for r, row in enumerate(rows):
        for c, cell in enumerate(row):
            x0, y0 = left + c * col_w, y + r * row_h
            draw.rectangle([x0, y0, x0 + col_w, y0 + row_h], outline="black", width=1)
            draw.text((x0 + 12, y0 + 9), cell, font=body_font, fill="black")
    y += len(rows) * row_h + 40

    for line in _paragraph_lines(3, 5, 82):
        draw.text((left, y), line, font=body_font, fill="black")
        y += 24

    draw.text((LAYOUT_PAGE_SIZE[0] // 2 - 6, 1040), "1", font=body_font, fill="black")
    return img


def write_layout_page_png(path: Path) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    # optimize=False and no metadata keep the bytes deterministic.
    build_layout_page().save(path, format="PNG", optimize=False)
    return path


# A text page with one photo-like picture (D-48), for `--save-figures` model tests.
FIGURE_PAGE_NAME = "figure-page.png"
# The picture: [left, top, right, bottom).
FIGURE_BOX = (145, 330, 705, 722)


def build_figure_page():
    """Title, a paragraph, a gradient "landscape" picture, its caption, a closing paragraph."""
    from PIL import Image, ImageDraw, ImageFont

    img = Image.new("RGB", LAYOUT_PAGE_SIZE, "white")
    draw = ImageDraw.Draw(img)
    title_font = ImageFont.load_default(size=34)
    body_font = ImageFont.load_default(size=18)
    left = 80

    draw.text((left, 80), "Annual Field Report", font=title_font, fill="black")
    y = 160
    for line in _paragraph_lines(2, 5, 74):
        draw.text((left, y), line, font=body_font, fill="black")
        y += 28

    x0, y0, x1, y1 = FIGURE_BOX
    w, h = x1 - x0, y1 - y0
    for row in range(h):
        for col in range(0, w, 4):
            colour = (80 + 120 * row // h, 140 + 80 * col // w, 220 - 150 * row // h)
            draw.rectangle([x0 + col, y0 + row, x0 + col + 3, y0 + row], fill=colour)
    draw.ellipse([x0 + 390, y0 + 40, x0 + 490, y0 + 140], fill=(250, 220, 60))
    draw.polygon([(x0, y1 - 1), (x0 + 210, y0 + 175), (x0 + 365, y1 - 1)], fill=(60, 90, 50))
    draw.polygon([(x0 + 245, y1 - 1), (x0 + 435, y0 + 210), (x1 - 1, y1 - 1)], fill=(40, 70, 40))

    draw.text((x0 + 120, y1 + 22), "Figure 1. Northern station, April.", font=body_font, fill="black")
    y = y1 + 90
    for line in _paragraph_lines(9, 5, 74):
        draw.text((left, y), line, font=body_font, fill="black")
        y += 28
    return img


# Region crops of the layout page for recognizer tests (spike S3). Boxes are the reference
# layout boxes in tests/fixtures/layout-page.reference.json (orders 3 and 6), rounded outward
# to whole pixels: [left, top, right, bottom).
REGION_CROPS = {
    "crop-text": (74, 150, 687, 293),
    "crop-table": (78, 525, 762, 710),
}


def write_region_crop(path: Path, box: tuple[int, int, int, int]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    build_layout_page().crop(box).save(path, format="PNG", optimize=False)
    return path


# --- Ingest fixtures (T3.1) -----------------------------------------------------------

# Displayed size of the marker picture: white, with a red block in the top-left corner, so
# any wrong rotation or mirroring moves the block.
MARKER_SIZE = (120, 80)
MARKER_BLOCK = (0, 0, 30, 20)


def _encode(img, fmt: str, **params) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format=fmt, **params)
    return buf.getvalue()


def build_marker():
    from PIL import Image, ImageDraw

    img = Image.new("RGB", MARKER_SIZE, "white")
    ImageDraw.Draw(img).rectangle(
        [MARKER_BLOCK[0], MARKER_BLOCK[1], MARKER_BLOCK[2] - 1, MARKER_BLOCK[3] - 1], fill=(255, 0, 0)
    )
    return img


def build_marker_exif6_jpeg() -> bytes:
    """Pixels stored rotated 90 degrees counter-clockwise; EXIF orientation 6 says
    "rotate 90 degrees clockwise to display", which gives back the marker picture."""
    from PIL import Image

    stored = build_marker().transpose(Image.Transpose.ROTATE_90)
    exif = Image.Exif()
    exif[0x0112] = 6
    return _encode(stored, "JPEG", quality=95, exif=exif.tobytes())


def build_multipage_tiff() -> bytes:
    """Three 100x60 pages in distinct shades of grey (page 1 darkest)."""
    from PIL import Image

    pages = [Image.new("RGB", (100, 60), (shade, shade, shade)) for shade in (40, 120, 200)]
    return _encode(pages[0], "TIFF", save_all=True, append_images=pages[1:])


def build_text_pdf_pages(count: int = 3) -> bytes:
    """`count` US Letter pages, page n saying "Page n of count" (a real text layer)."""
    objects: list[bytes] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"",  # pages tree, filled in below
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ]
    kids = []
    for n in range(1, count + 1):
        page_obj, content_obj = len(objects) + 1, len(objects) + 2
        kids.append(f"{page_obj} 0 R")
        content = f"BT /F1 28 Tf 72 700 Td (Page {n} of {count}) Tj ET\n".encode("ascii")
        objects.append(
            (
                f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH_PT} {PAGE_HEIGHT_PT}] "
                f"/Resources << /Font << /F1 3 0 R >> >> /Contents {content_obj} 0 R >>"
            ).encode("ascii")
        )
        objects.append(_stream(content))
    objects[1] = f"<< /Type /Pages /Kids [{' '.join(kids)}] /Count {count} >>".encode("ascii")
    return _pdf_bytes(objects)


def build_scanned_pdf() -> bytes:
    """One US Letter page that is only an image (the layout page at 72 dpi): no text layer."""
    from PIL import Image

    img = build_layout_page().resize((PAGE_WIDTH_PT, PAGE_HEIGHT_PT), Image.Resampling.LANCZOS)
    pixels = zlib.compress(img.tobytes(), 9)
    content = f"q {PAGE_WIDTH_PT} 0 0 {PAGE_HEIGHT_PT} 0 0 cm /Im0 Do Q\n".encode("ascii")
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        (
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH_PT} {PAGE_HEIGHT_PT}] "
            "/Resources << /XObject << /Im0 5 0 R >> >> /Contents 4 0 R >>"
        ).encode("ascii"),
        _stream(content),
        _stream(
            pixels,
            (
                f" /Type /XObject /Subtype /Image /Width {img.width} /Height {img.height}"
                " /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode"
            ).encode("ascii"),
        ),
    ]
    return _pdf_bytes(objects)


def _png(img) -> bytes:
    return _encode(img, "PNG", optimize=False)


# Every fixture, by file name -> builder returning its bytes. main() writes them all.
FIXTURES: dict[str, Callable[[], bytes]] = {
    TEXT_PDF_NAME: build_text_pdf,
    LAYOUT_PAGE_NAME: lambda: _png(build_layout_page()),
    FIGURE_PAGE_NAME: lambda: _png(build_figure_page()),
    **{f"{name}.png": (lambda box=box: _png(build_layout_page().crop(box))) for name, box in REGION_CROPS.items()},
    "marker.png": lambda: _png(build_marker()),
    "marker.bmp": lambda: _encode(build_marker(), "BMP"),
    "marker.webp": lambda: _encode(build_marker(), "WEBP", lossless=True),
    "marker-exif6.jpg": build_marker_exif6_jpeg,
    "multipage-3.tiff": build_multipage_tiff,
    "text-3page.pdf": build_text_pdf_pages,
    "scanned-1page.pdf": build_scanned_pdf,
    # Broken and unsupported inputs.
    "corrupt.png": lambda: b"\x89PNG\r\n\x1a\n" + b"this is not a real png chunk stream" * 4,
    "truncated.jpg": lambda: build_marker_exif6_jpeg()[:200],
    "corrupt.pdf": lambda: b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\ngarbage",
    "empty.png": lambda: b"",
    "empty.pdf": lambda: b"",
    "notes.txt": lambda: b"not a document\n",
}


def main() -> None:
    FIXTURES_DIR.mkdir(parents=True, exist_ok=True)
    for name, build in FIXTURES.items():
        path = FIXTURES_DIR / name
        path.write_bytes(build())
        print(f"wrote {path.relative_to(REPO_ROOT).as_posix()} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
