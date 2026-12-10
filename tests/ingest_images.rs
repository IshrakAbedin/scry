//! T3.2: image inputs decode to RGB pages, with EXIF orientation applied first.
//! Fixtures come from tools/make_fixtures.py (marker: 120x80, red block in the top-left).

use std::fs;
use std::path::PathBuf;

use image::RgbImage;
use scry::error::{Error, ExitStatus};
use scry::ingest::image::load_image_pages;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn assert_marker(page: &RgbImage, name: &str) {
    assert_eq!(page.dimensions(), (120, 80), "{name}: displayed size");
    let [r, g, b] = page.get_pixel(5, 5).0;
    assert!(
        r > 200 && g < 60 && b < 60,
        "{name}: top-left is red, got {:?}",
        [r, g, b]
    );
    let corner = page.get_pixel(114, 74).0;
    assert!(
        corner.iter().all(|&c| c > 200),
        "{name}: bottom-right is white, got {corner:?}"
    );
}

#[test]
fn every_single_image_format_decodes_to_one_rgb_page() {
    for name in [
        "marker.png",
        "marker.bmp",
        "marker.webp",
        "marker-exif6.jpg",
    ] {
        let pages = load_image_pages(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pages.len(), 1, "{name}");
        assert_marker(&pages[0], name);
    }
}

#[test]
fn exif_orientation_is_applied_before_anything_else() {
    // Stored as 80x120 (rotated); EXIF orientation 6 turns it back into the 120x80 marker.
    let pages = load_image_pages(&fixture("marker-exif6.jpg")).unwrap();
    assert_marker(&pages[0], "marker-exif6.jpg");
}

#[test]
fn multi_page_tiff_yields_every_page_in_order() {
    let pages = load_image_pages(&fixture("multipage-3.tiff")).unwrap();
    let shades: Vec<u8> = pages
        .iter()
        .map(|p| {
            assert_eq!(p.dimensions(), (100, 60));
            p.get_pixel(1, 1).0[0]
        })
        .collect();
    assert_eq!(shades, [40, 120, 200]);
}

#[test]
fn paths_with_spaces_and_non_ascii_characters_work() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("dír with späces");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("märker ü.png");
    fs::copy(fixture("marker.png"), &path).unwrap();
    assert_marker(&load_image_pages(&path).unwrap()[0], "copied marker");
}

#[test]
fn format_is_detected_from_content_not_extension() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("actually-a-png.jpg");
    fs::copy(fixture("marker.png"), &path).unwrap();
    assert_marker(&load_image_pages(&path).unwrap()[0], "misnamed png");
}

fn input_error(name: &str) -> String {
    let err = load_image_pages(&fixture(name)).expect_err(name);
    assert!(matches!(err, Error::Input { .. }), "{name}: {err:?}");
    assert_eq!(err.exit_status(), ExitStatus::Failure);
    let text = err.to_string();
    assert!(
        text.contains(name),
        "{name}: the message names the file: {text}"
    );
    text
}

#[test]
fn broken_files_give_clean_input_errors() {
    for name in ["corrupt.png", "truncated.jpg"] {
        let text = input_error(name);
        assert!(text.contains("could not decode"), "{text}");
    }
    assert!(input_error("empty.png").contains("empty"));
    assert!(input_error("notes.txt").contains("not a supported image"));
}

#[test]
fn missing_file_is_an_input_error() {
    let err = load_image_pages(&fixture("does-not-exist.png")).unwrap_err();
    assert!(matches!(err, Error::Input { .. }), "{err:?}");
}
