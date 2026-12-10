//! Build script: fetch the pinned PDFium shared library and bundle it next to the binary.
//!
//! AGENTS.md §8a: native libraries are never a manual install. The archive comes from a pinned
//! release, its sha256 is verified, it is cached inside the repo (`.cache/native/`, set through
//! `SCRY_NATIVE_CACHE_DIR` in `.cargo/config.toml`), and the library is copied into the target
//! profile directory (next to the binary, and into `deps/` for test executables).
//! See DECISIONS.md D-8.

use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[path = "build/pdfium_assets.rs"]
mod pdfium_assets;

use pdfium_assets::{PDFIUM_BUILD, PdfiumAsset, asset_for};

type BuildResult<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/pdfium_assets.rs");
    println!("cargo:rerun-if-env-changed=SCRY_NATIVE_CACHE_DIR");

    if let Err(err) = run() {
        // Fail the build with a clear message rather than producing a binary that can't open PDFs.
        panic!("scry build.rs: could not provide the PDFium library: {err}");
    }
}

fn run() -> BuildResult<()> {
    let os = env::var("CARGO_CFG_TARGET_OS")?;
    let arch = env::var("CARGO_CFG_TARGET_ARCH")?;
    let Some(asset) = asset_for(&os, &arch) else {
        println!(
            "cargo:warning=no pinned PDFium build for {os}/{arch}; PDF input will be unavailable"
        );
        return Ok(());
    };

    let cache_root = match env::var_os("SCRY_NATIVE_CACHE_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var("CARGO_MANIFEST_DIR")?)
            .join(".cache")
            .join("native"),
    };
    let lib_dir = cache_root
        .join("pdfium")
        .join(format!("chromium-{PDFIUM_BUILD}"))
        .join(asset.archive.trim_end_matches(".tgz"));
    let lib_path = lib_dir.join(asset.lib_file);

    if !lib_path.is_file() {
        fetch_and_extract(&asset, &lib_dir)?;
    }

    // Dev fallback for `scry::ingest::pdfium::bind` in debug builds.
    println!(
        "cargo:rustc-env=SCRY_PDFIUM_DEV_LIB_DIR={}",
        lib_dir.display()
    );

    for dir in profile_dirs()? {
        let dest = dir.join(asset.lib_file);
        if !same_size(&lib_path, &dest) {
            fs::copy(&lib_path, &dest)?;
        }
    }
    Ok(())
}

fn fetch_and_extract(asset: &PdfiumAsset, lib_dir: &Path) -> BuildResult<()> {
    let url = asset.url();
    let mut response = ureq::get(&url).call()?;
    let mut archive = Vec::new();
    response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .reader()
        .read_to_end(&mut archive)?;

    let actual = hex(&Sha256::digest(&archive));
    if actual != asset.sha256 {
        return Err(format!(
            "sha256 mismatch for {url}: expected {}, got {actual}",
            asset.sha256
        )
        .into());
    }

    fs::create_dir_all(lib_dir)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive.as_slice()));
    let mut found = false;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().replace('\\', "/");
        let path = path.trim_start_matches("./");
        let dest = if path == asset.lib_in_archive {
            found = true;
            lib_dir.join(asset.lib_file)
        } else if path == "LICENSE" {
            lib_dir.join("LICENSE")
        } else {
            continue;
        };
        // Write to a temporary name first so an interrupted build never leaves a partial library.
        let tmp = dest.with_extension("part");
        io::copy(&mut entry, &mut fs::File::create(&tmp)?)?;
        fs::rename(&tmp, &dest)?;
    }
    if !found {
        return Err(format!("{} not found inside {url}", asset.lib_in_archive).into());
    }
    Ok(())
}

/// The profile directory that holds the final binary (`target/<profile>/`), plus its `deps/`
/// when present (older layouts put test executables there).
///
/// Found by walking up from OUT_DIR to the nearest `build` directory: its parent is the
/// profile directory, in both the classic layout (`target/<profile>/build/<pkg>-<hash>/out`)
/// and the newer build-dir layout (`target/<profile>/build/<pkg>/<hash>/out`). The `PROFILE`
/// variable cannot be used, as it says `release` for custom profiles such as `dist`. If
/// `build.build-dir` points outside the target dir, nothing is found: we warn, and debug
/// builds fall back to the cache path.
fn profile_dirs() -> BuildResult<Vec<PathBuf>> {
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let Some(profile_dir) = out_dir
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent)
    else {
        println!(
            "cargo:warning=could not locate the profile output folder from OUT_DIR; \
             PDFium was not copied next to the binary"
        );
        return Ok(Vec::new());
    };
    let mut dirs = vec![profile_dir.to_path_buf()];
    let deps = profile_dir.join("deps");
    if deps.is_dir() {
        dirs.push(deps);
    }
    Ok(dirs)
}

fn same_size(a: &Path, b: &Path) -> bool {
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.len() == b.len(),
        _ => false,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
