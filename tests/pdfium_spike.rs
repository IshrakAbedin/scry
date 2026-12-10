//! Spike S1: PDFium (bundled by build.rs) renders a fixture PDF and extracts its text layer.
//! Fixture: tests/fixtures/text-1page.pdf, made by tools/make_fixtures.py.

use std::path::PathBuf;

use scry::ingest::pdfium;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

#[test]
fn renders_first_page_to_rgb_at_requested_dpi() {
    let pdfium = pdfium::bind().expect("bundled PDFium library loads");
    let page = pdfium::render_page_rgb(&pdfium, &fixture("text-1page.pdf"), 0, 72.0)
        .expect("page 1 renders");

    // US Letter at 72 dpi is 612 x 792 px; RGB is 3 bytes per pixel.
    assert_eq!((page.width(), page.height()), (612, 792));
    assert_eq!(page.as_raw().len(), 612 * 792 * 3);

    // The fixture has a filled black box at x 72..272, y (from top) 192..292.
    let inside = page.get_pixel(172, 242).0;
    let corner = page.get_pixel(5, 5).0;
    assert_eq!(inside, [0, 0, 0], "box interior is black");
    assert_eq!(corner, [255, 255, 255], "page background is white");
}

#[test]
fn extracts_text_layer_of_first_page() {
    let pdfium = pdfium::bind().expect("bundled PDFium library loads");
    let text = pdfium::page_text(&pdfium, &fixture("text-1page.pdf"), 0).expect("text extracts");
    assert!(text.contains("Hello scry 12345"), "got: {text:?}");
}
