//! T3.3: PDF inputs render at the requested DPI, page by page, with their text layers.
//! Fixtures from tools/make_fixtures.py: text-3page.pdf ("Page n of 3"), scanned-1page.pdf
//! (image only), corrupt.pdf, empty.pdf. PDFium is bundled by build.rs (D-8).

use std::fs;
use std::path::{Path, PathBuf};

use scry::error::{Error, ExitStatus};
use scry::ingest::pdf::PdfFile;
use scry::ingest::pdfium;
use scry::ingest::pdfium::Pdfium;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// The process-wide bundled library. Release-mode test executables have no dev fallback, so
/// they point at the build cache explicitly (the path is baked in by build.rs).
fn pdfium() -> &'static Pdfium {
    pdfium::shared()
        .or_else(|_| pdfium::shared_from_dir(Path::new(env!("SCRY_PDFIUM_DEV_LIB_DIR"))))
        .expect("bundled PDFium loads")
}

#[test]
fn concurrent_callers_share_one_binding() {
    // Regression: pdfium-render's bindings are process-global; binding from two threads at
    // once failed with PdfiumLibraryBindingsAlreadyInitialized.
    let handles: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(|| pdfium() as *const Pdfium as usize))
        .collect();
    let addresses: Vec<usize> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert!(
        addresses.windows(2).all(|w| w[0] == w[1]),
        "one shared instance"
    );
}

#[test]
fn counts_pages_and_renders_at_the_requested_dpi() {
    let pdfium = pdfium();
    let pdf = PdfFile::open(pdfium, &fixture("text-3page.pdf")).unwrap();
    assert_eq!(pdf.page_count(), 3);
    // US Letter is 612 x 792 pt: 72 dpi keeps points, 200 dpi (the default) scales by 200/72.
    assert_eq!(pdf.render(2, 72).unwrap().dimensions(), (612, 792));
    assert_eq!(pdf.render(2, 200).unwrap().dimensions(), (1700, 2200));
}

#[test]
fn text_layer_is_extracted_per_page() {
    let pdfium = pdfium();
    let pdf = PdfFile::open(pdfium, &fixture("text-3page.pdf")).unwrap();
    for n in 1..=3 {
        let text = pdf.text(n).unwrap();
        assert!(
            text.contains(&format!("Page {n} of 3")),
            "page {n}: {text:?}"
        );
    }
}

#[test]
fn page_selection_combines_with_the_page_count() {
    let pdfium = pdfium();
    let pdf = PdfFile::open(pdfium, &fixture("text-3page.pdf")).unwrap();
    let ranges = "2-".parse().unwrap();
    assert_eq!(pdf.selected_pages(Some(&ranges)).unwrap(), vec![2, 3]);
    assert_eq!(pdf.selected_pages(None).unwrap(), vec![1, 2, 3]);
    let err = pdf
        .selected_pages(Some(&"7-".parse().unwrap()))
        .unwrap_err();
    assert!(matches!(err, Error::Input { .. }), "{err:?}");
    assert!(err.to_string().contains("selects no pages"), "{err}");
}

#[test]
fn scanned_pdf_renders_but_has_no_text_layer() {
    let pdfium = pdfium();
    let pdf = PdfFile::open(pdfium, &fixture("scanned-1page.pdf")).unwrap();
    assert_eq!(pdf.page_count(), 1);
    assert!(pdf.text(1).unwrap().trim().is_empty());
    let page = pdf.render(1, 72).unwrap();
    let dark = page
        .pixels()
        .filter(|p| p.0.iter().all(|&c| c < 100))
        .count();
    assert!(
        dark > 1000,
        "the page image has visible content ({dark} dark pixels)"
    );
}

#[test]
fn page_numbers_outside_the_document_are_errors() {
    let pdfium = pdfium();
    let pdf = PdfFile::open(pdfium, &fixture("text-3page.pdf")).unwrap();
    for n in [0, 4] {
        let err = pdf.render(n, 72).unwrap_err();
        assert!(err.to_string().contains("page"), "{err}");
    }
}

#[test]
fn broken_pdfs_give_clean_input_errors() {
    let pdfium = pdfium();
    for name in ["corrupt.pdf", "empty.pdf", "does-not-exist.pdf"] {
        let err = PdfFile::open(pdfium, &fixture(name)).expect_err(name);
        assert!(matches!(err, Error::Input { .. }), "{name}: {err:?}");
        assert_eq!(err.exit_status(), ExitStatus::Failure);
        assert!(err.to_string().contains(name), "{name}: {err}");
    }
}

#[test]
fn non_ascii_paths_work() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("dír ü").join("résumé 3.pdf");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::copy(fixture("text-3page.pdf"), &path).unwrap();
    let pdfium = pdfium();
    assert_eq!(PdfFile::open(pdfium, &path).unwrap().page_count(), 3);
}

#[test]
fn text_layer_stats_tell_text_pages_from_scans() {
    use scry::ingest::text_layer::Usability;

    let text_pdf = PdfFile::open(pdfium(), &fixture("text-3page.pdf")).unwrap();
    let stats = text_pdf.text_layer(1).unwrap();
    assert!(stats.image_coverage < 0.01, "{stats:?}");
    assert_eq!(stats.usability(), Usability::Usable, "{stats:?}");

    let scan = PdfFile::open(pdfium(), &fixture("scanned-1page.pdf")).unwrap();
    let stats = scan.text_layer(1).unwrap();
    assert!(stats.image_coverage > 0.99, "{stats:?}");
    assert!(!matches!(stats.usability(), Usability::Usable), "{stats:?}");
}
