//! Loading the bundled PDFium library, rendering pages and reading text layers.
//!
//! PDFium is a shared library that `build.rs` places next to the binary (DECISIONS.md D-8).
//! It is bound by explicit path, never from a system-wide install.

use std::path::{Path, PathBuf};

use image::RgbImage;
use pdfium_render::prelude::{PdfDocument, PdfPage, PdfRenderConfig, Pdfium, PdfiumError};

/// Errors from the PDF backend.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error(
        "the PDFium library was not found (looked in: {}); it ships next to the scry binary, \
         so reinstall scry or keep the library in the same folder",
        display_paths(.searched)
    )]
    LibraryNotFound { searched: Vec<PathBuf> },
    #[error("page {page} does not exist (the document has {count} pages)")]
    PageOutOfRange { page: u32, count: u32 },
    #[error(transparent)]
    Pdfium(#[from] PdfiumError),
}

fn display_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Directories to search for the PDFium library, given the running executable's path:
/// the executable's own folder, plus the profile folder when running from Cargo's `deps/`
/// (test binaries).
pub fn library_dirs(exe: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = exe.parent() {
        dirs.push(dir.to_path_buf());
        if dir.file_name().is_some_and(|name| name == "deps")
            && let Some(profile) = dir.parent()
        {
            dirs.push(profile.to_path_buf());
        }
    }
    dirs
}

/// Find the bundled PDFium library without loading it.
pub fn locate() -> Result<PathBuf, PdfError> {
    let dirs = std::env::current_exe()
        .map(|exe| library_dirs(&exe))
        .unwrap_or_default()
        .into_iter()
        .chain(dev_lib_dir());

    let mut searched = Vec::new();
    for dir in dirs {
        let path = Pdfium::pdfium_platform_library_name_at_path(&dir);
        if path.is_file() {
            return Ok(path);
        }
        searched.push(path);
    }
    Err(PdfError::LibraryNotFound { searched })
}

/// Bind to the bundled PDFium library.
pub fn bind() -> Result<Pdfium, PdfError> {
    let bindings = Pdfium::bind_to_library(locate()?)?;
    Ok(Pdfium::new(bindings))
}

/// Debug builds also look in the repo-local build cache (DECISIONS.md D-8).
fn dev_lib_dir() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        option_env!("SCRY_PDFIUM_DEV_LIB_DIR").map(PathBuf::from)
    } else {
        None
    }
}

/// Render one page (0-based) to an RGB image at `dpi` dots per inch.
pub fn render_page_rgb(
    pdfium: &Pdfium,
    pdf: &Path,
    page_index: u32,
    dpi: f32,
) -> Result<RgbImage, PdfError> {
    let document = pdfium.load_pdf_from_file(pdf, None)?;
    let page = get_page(&document, page_index)?;
    let config = PdfRenderConfig::new().scale_page_by_factor(dpi / 72.0);
    Ok(page.render_with_config(&config)?.as_image()?.into_rgb8())
}

/// The text layer of one page (0-based), as PDFium extracts it.
pub fn page_text(pdfium: &Pdfium, pdf: &Path, page_index: u32) -> Result<String, PdfError> {
    let document = pdfium.load_pdf_from_file(pdf, None)?;
    Ok(get_page(&document, page_index)?.text()?.all())
}

fn get_page<'a>(document: &'a PdfDocument<'_>, page_index: u32) -> Result<PdfPage<'a>, PdfError> {
    let pages = document.pages();
    // PDFium counts pages with a non-negative i32.
    let count = u32::try_from(pages.len()).unwrap_or(0);
    let out_of_range = PdfError::PageOutOfRange {
        page: page_index.saturating_add(1),
        count,
    };
    match i32::try_from(page_index) {
        Ok(index) if page_index < count => Ok(pages.get(index)?),
        _ => Err(out_of_range),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[path = "../../../../build/pdfium_assets.rs"]
    mod pdfium_assets;

    #[test]
    fn library_dirs_for_installed_binary_is_its_folder() {
        let exe = Path::new("opt").join("scry").join("scry");
        assert_eq!(library_dirs(&exe), vec![Path::new("opt").join("scry")]);
    }

    #[test]
    fn library_dirs_for_test_binary_includes_profile_folder() {
        let deps = Path::new("target").join("debug").join("deps");
        let exe = deps.join("pdfium_spike-0123");
        assert_eq!(
            library_dirs(&exe),
            vec![deps, Path::new("target").join("debug")]
        );
    }

    #[test]
    fn every_supported_target_has_a_pinned_asset() {
        for (os, arch) in [
            ("windows", "x86_64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("macos", "aarch64"),
        ] {
            let asset = pdfium_assets::asset_for(os, arch)
                .unwrap_or_else(|| panic!("no asset for {os}/{arch}"));
            assert_eq!(asset.sha256.len(), 64);
            assert!(asset.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(asset.url().ends_with(asset.archive));
            assert!(asset.lib_in_archive.ends_with(asset.lib_file));
        }
        assert_eq!(pdfium_assets::asset_for("freebsd", "x86_64"), None);
    }
}
