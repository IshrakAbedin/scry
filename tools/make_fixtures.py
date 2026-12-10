"""Generate small, deterministic test fixtures into tests/fixtures/.

Usage (from the repo root):
    scripts/uv.sh run python tools/make_fixtures.py

The PDF is written by hand (no third-party PDF library) so that output bytes are fully
deterministic: no timestamps, no random IDs.
"""

from __future__ import annotations

from pathlib import Path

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


def main() -> None:
    written = [
        write_text_pdf(FIXTURES_DIR / TEXT_PDF_NAME),
        write_layout_page_png(FIXTURES_DIR / LAYOUT_PAGE_NAME),
    ] + [write_region_crop(FIXTURES_DIR / f"{name}.png", box) for name, box in REGION_CROPS.items()]
    for path in written:
        print(f"wrote {path.relative_to(REPO_ROOT).as_posix()} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
