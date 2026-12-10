//! Loading the bundled PDFium library (DECISIONS.md D-8).
//!
//! PDFium is a shared library that `build.rs` places next to the binary. It is bound by
//! explicit path, never from a system-wide install. Rendering lives in `ingest::pdf`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub use pdfium_render::prelude::Pdfium;
use pdfium_render::prelude::PdfiumError;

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

/// The process-wide PDFium instance, bound on first use.
///
/// pdfium-render's bindings are global to the process: binding twice (even from different
/// threads) fails with `PdfiumLibraryBindingsAlreadyInitialized`. Everything therefore shares
/// one instance.
pub fn shared() -> Result<&'static Pdfium, PdfError> {
    shared_with(|| bind_path(&locate()?))
}

/// Like [`shared`], but binds the library in `dir`. For tests: Cargo's newer build-dir layout
/// puts release-mode test executables away from the copied library, and they have no dev
/// fallback, so they pass the build cache (`SCRY_PDFIUM_DEV_LIB_DIR`, set by build.rs).
pub fn shared_from_dir(dir: &Path) -> Result<&'static Pdfium, PdfError> {
    shared_with(|| {
        let path = Pdfium::pdfium_platform_library_name_at_path(dir);
        if !path.is_file() {
            return Err(PdfError::LibraryNotFound {
                searched: vec![path],
            });
        }
        bind_path(&path)
    })
}

static SHARED: OnceLock<Pdfium> = OnceLock::new();
static INIT: Mutex<()> = Mutex::new(());

fn shared_with(
    bind: impl FnOnce() -> Result<Pdfium, PdfError>,
) -> Result<&'static Pdfium, PdfError> {
    if let Some(pdfium) = SHARED.get() {
        return Ok(pdfium);
    }
    // Serialise first-time binding; a poisoned lock only means another thread panicked.
    let _guard = INIT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(pdfium) = SHARED.get() {
        return Ok(pdfium);
    }
    let pdfium = bind()?;
    Ok(SHARED.get_or_init(|| pdfium))
}

fn bind_path(path: &Path) -> Result<Pdfium, PdfError> {
    let bindings = Pdfium::bind_to_library(path)?;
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

// The pinned PDFium assets, shared with build.rs, for the tests below. Declared at file
// scope: here `#[path]` is relative to `src/ingest/`, which exists. Inside the inline `tests`
// module it would start from the non-existent `src/ingest/pdfium/tests/`, which only Windows
// tolerates (it normalises `..` as text; Linux and macOS resolve it on disk).
#[cfg(test)]
#[path = "../../build/pdfium_assets.rs"]
mod pdfium_assets;

#[cfg(test)]
mod tests {
    use super::*;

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
