//! T3.4: when is a PDF page's native text layer usable, and what does `--ocr` do with it.
//! The heuristic (SPEC §2.1, D-22): enough real characters, little garbage, and no image
//! covering the page.

use scry::cli::{OcrArg, parse_from};
use scry::ingest::text_layer::{
    MIN_TEXT_CHARS, OcrMode, PAGE_COVERING_IMAGE, PageSource, TextLayerStats, Usability, choose,
};

fn stats(text: &str, image_coverage: f64) -> TextLayerStats {
    TextLayerStats::new(text, image_coverage)
}

#[test]
fn counts_non_whitespace_characters_and_garbage() {
    let s = stats("  Hello\n wörld \u{FFFD}\u{E000} ", 0.0);
    assert_eq!(s.chars, 12);
    assert_eq!(s.garbage, 2, "replacement and private-use characters");
}

#[test]
fn ordinary_text_page_is_usable() {
    let s = stats("Quarterly report: revenue grew 12% year over year.", 0.0);
    assert_eq!(s.usability(), Usability::Usable);
}

#[test]
fn too_little_text_is_not_usable() {
    let short = "x".repeat(MIN_TEXT_CHARS - 1);
    assert!(matches!(
        stats(&short, 0.0).usability(),
        Usability::TooLittleText { .. }
    ));
    let enough = "x".repeat(MIN_TEXT_CHARS);
    assert_eq!(stats(&enough, 0.0).usability(), Usability::Usable);
    assert!(matches!(
        stats("   \n\t ", 0.0).usability(),
        Usability::TooLittleText { .. }
    ));
}

#[test]
fn page_covering_image_wins_over_text() {
    // A scan with an invisible OCR layer: text is present, but the page is an image.
    let text = "Some long hidden OCR text from a previous scanner run.";
    assert!(matches!(
        stats(text, PAGE_COVERING_IMAGE).usability(),
        Usability::PageCoveringImage { .. }
    ));
    assert_eq!(
        stats(text, PAGE_COVERING_IMAGE - 0.01).usability(),
        Usability::Usable
    );
}

#[test]
fn mostly_garbage_text_is_not_usable() {
    let garbage = format!("{}{}", "\u{FFFD}".repeat(20), "abcdefghij");
    assert!(matches!(
        stats(&garbage, 0.0).usability(),
        Usability::Garbled { .. }
    ));
}

#[test]
fn ocr_mode_decides_per_page() {
    let good = stats("A perfectly normal paragraph of text.", 0.0).usability();
    let bad = stats("", 1.0).usability();
    assert_eq!(choose(OcrMode::Auto, &good), PageSource::Native);
    assert_eq!(choose(OcrMode::Auto, &bad), PageSource::Ocr);
    assert_eq!(choose(OcrMode::Always, &good), PageSource::Ocr);
    assert_eq!(choose(OcrMode::Always, &bad), PageSource::Ocr);
    // `never` never runs the models: whatever text layer exists (maybe none) is used.
    assert_eq!(choose(OcrMode::Never, &good), PageSource::Native);
    assert_eq!(choose(OcrMode::Never, &bad), PageSource::Native);
}

#[test]
fn cli_flag_maps_to_the_library_mode() {
    let cli = parse_from(["scry", "a.pdf", "--ocr", "never"]).unwrap();
    assert_eq!(cli.run.ocr, OcrArg::Never);
    assert_eq!(OcrMode::from(cli.run.ocr), OcrMode::Never);
    assert_eq!(OcrMode::from(OcrArg::Auto), OcrMode::Auto);
    assert_eq!(OcrMode::from(OcrArg::Always), OcrMode::Always);
}
