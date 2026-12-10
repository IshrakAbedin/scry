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


def main() -> None:
    written = [write_text_pdf(FIXTURES_DIR / TEXT_PDF_NAME)]
    for path in written:
        print(f"wrote {path.relative_to(REPO_ROOT).as_posix()} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
