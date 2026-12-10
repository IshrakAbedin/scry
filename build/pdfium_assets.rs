//! Pinned PDFium prebuilt archives (bblanchon/pdfium-binaries), one per supported target.
//!
//! Shared by `build.rs` (download, verify, extract) and by the library's unit tests.
//! The PDFium build must match the `pdfium-render` API feature (`pdfium_latest` = 8179 in
//! pdfium-render 0.9.7). To upgrade: change `PDFIUM_BUILD` and every digest together.
//! Digests are the GitHub release asset digests, checked on 2026-12-10.

/// Chromium/PDFium build number of the pinned release.
pub const PDFIUM_BUILD: &str = "8179";

/// One downloadable archive and where the shared library sits inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfiumAsset {
    /// Release asset file name, e.g. `pdfium-win-x64.tgz`.
    pub archive: &'static str,
    /// Lower-case hex sha256 of the archive.
    pub sha256: &'static str,
    /// Path of the shared library inside the archive (always `/`-separated).
    pub lib_in_archive: &'static str,
    /// File name of the shared library once extracted.
    pub lib_file: &'static str,
}

impl PdfiumAsset {
    pub fn url(&self) -> String {
        format!(
            "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/{}/{}",
            PDFIUM_BUILD, self.archive
        )
    }
}

/// The asset for a Cargo target (`CARGO_CFG_TARGET_OS`, `CARGO_CFG_TARGET_ARCH`), if supported.
pub fn asset_for(target_os: &str, target_arch: &str) -> Option<PdfiumAsset> {
    let asset = match (target_os, target_arch) {
        ("windows", "x86_64") => PdfiumAsset {
            archive: "pdfium-win-x64.tgz",
            sha256: "836a77c9053f624839c66010cddea7b675628a36b8831d2330178bb169d241b6",
            lib_in_archive: "bin/pdfium.dll",
            lib_file: "pdfium.dll",
        },
        ("linux", "x86_64") => PdfiumAsset {
            archive: "pdfium-linux-x64.tgz",
            sha256: "b4766a6bf2856efbcc6c3cc7d6ae9022bdc6bb36ddc1acdd92d1f1873f773f4b",
            lib_in_archive: "lib/libpdfium.so",
            lib_file: "libpdfium.so",
        },
        ("linux", "aarch64") => PdfiumAsset {
            archive: "pdfium-linux-arm64.tgz",
            sha256: "18bb6d568257b28d14f6c3b8bfb48caf73d4615b319ca4d43b424c2a03431d9f",
            lib_in_archive: "lib/libpdfium.so",
            lib_file: "libpdfium.so",
        },
        ("macos", "aarch64") => PdfiumAsset {
            archive: "pdfium-mac-arm64.tgz",
            sha256: "44b7c6f55dd33454d0909728bd0adf6c86a8e141b36f07a6b6f50e228e1dfb46",
            lib_in_archive: "lib/libpdfium.dylib",
            lib_file: "libpdfium.dylib",
        },
        _ => return None,
    };
    Some(asset)
}
