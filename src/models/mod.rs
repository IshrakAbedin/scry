//! Model files: where they live, what is expected (the manifest), and whether they are intact.
//!
//! The manifest (`models/manifest.toml`) is compiled into the binary, so the expectations
//! travel with it. Paths in the manifest use `/` and are resolved portably.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::Error;

const BUILTIN_MANIFEST: &str = include_str!("../../models/manifest.toml");

/// One model directory and the Hugging Face revision it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ModelEntry {
    pub dir: String,
    pub repo: String,
    pub revision: String,
}

impl ModelEntry {
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/tree/{}",
            self.repo, self.revision
        )
    }
}

/// One checked file, relative to the models directory (`/`-separated).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

impl FileEntry {
    /// The model directory this file belongs to.
    pub fn model_dir(&self) -> &str {
        self.path.split('/').next().unwrap_or_default()
    }

    fn resolve(&self, models_dir: &Path) -> PathBuf {
        self.path
            .split('/')
            .fold(models_dir.to_path_buf(), |p, part| p.join(part))
    }
}

/// The expected model files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    #[serde(rename = "model", default)]
    pub models: Vec<ModelEntry>,
    #[serde(rename = "file", default)]
    pub files: Vec<FileEntry>,
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("invalid model manifest: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("manifest file `{0}` is not inside a listed model directory")]
    FileOutsideModel(String),
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let manifest: Manifest = toml::from_str(text)?;
        for file in &manifest.files {
            if !manifest.models.iter().any(|m| m.dir == file.model_dir()) {
                return Err(ManifestError::FileOutsideModel(file.path.clone()));
            }
        }
        Ok(manifest)
    }

    /// The manifest compiled into this binary.
    pub fn builtin() -> Self {
        // Invariant: the embedded manifest is valid; `builtin_manifest_lists_the_pinned_models`
        // checks it on every test run.
        #[allow(clippy::expect_used)]
        Self::parse(BUILTIN_MANIFEST).expect("embedded models/manifest.toml is valid")
    }

    fn files_of<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'a FileEntry> + 'a {
        self.files.iter().filter(move |f| f.model_dir() == dir)
    }
}

/// The models directory: the `--models-dir` flag, else `SCRY_MODELS_DIR` (if non-empty), else
/// `models/` next to the binary. `dev_dir` (debug builds: the repo's `models/`) is used only
/// when nothing exists next to the binary.
pub fn resolve_models_dir(
    flag: Option<&Path>,
    env: Option<&OsStr>,
    exe_dir: &Path,
    dev_dir: Option<&Path>,
) -> PathBuf {
    if let Some(flag) = flag {
        return flag.to_path_buf();
    }
    if let Some(env) = env.filter(|v| !v.is_empty()) {
        return PathBuf::from(env);
    }
    let next_to_binary = exe_dir.join("models");
    match dev_dir {
        Some(dev) if !next_to_binary.is_dir() => dev.to_path_buf(),
        _ => next_to_binary,
    }
}

/// State of one manifest file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileStatus {
    Missing,
    WrongSize {
        actual: u64,
    },
    /// Present with the expected size; the hash was not checked.
    SizeOk,
    Verified,
    HashMismatch {
        actual: String,
    },
    Unreadable {
        error: String,
    },
}

impl FileStatus {
    pub fn is_ok(&self) -> bool {
        matches!(self, FileStatus::SizeOk | FileStatus::Verified)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    pub entry: FileEntry,
    pub path: PathBuf,
    pub status: FileStatus,
}

/// Check every manifest file: presence and size, plus sha256 when `verify_hash` is set.
pub fn check(models_dir: &Path, manifest: &Manifest, verify_hash: bool) -> Vec<FileReport> {
    manifest
        .files
        .iter()
        .map(|entry| {
            let path = entry.resolve(models_dir);
            let status = file_status(&path, entry, verify_hash);
            FileReport {
                entry: entry.clone(),
                path,
                status,
            }
        })
        .collect()
}

fn file_status(path: &Path, entry: &FileEntry, verify_hash: bool) -> FileStatus {
    let actual = match fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta.len(),
        _ => return FileStatus::Missing,
    };
    if actual != entry.size {
        return FileStatus::WrongSize { actual };
    }
    if !verify_hash {
        return FileStatus::SizeOk;
    }
    match sha256_file(path) {
        Ok(hash) if hash.eq_ignore_ascii_case(&entry.sha256) => FileStatus::Verified,
        Ok(hash) => FileStatus::HashMismatch { actual: hash },
        Err(e) => FileStatus::Unreadable {
            error: e.to_string(),
        },
    }
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The directory of model `dir`, if it and its manifest files are present with the right sizes.
pub fn require(models_dir: &Path, manifest: &Manifest, dir: &str) -> Result<PathBuf, Error> {
    let model_path = models_dir.join(dir);
    let complete = model_path.is_dir()
        && manifest.files_of(dir).all(|entry| {
            file_status(&entry.resolve(models_dir), entry, false) == FileStatus::SizeOk
        });
    if complete {
        Ok(model_path)
    } else {
        Err(Error::ModelMissing {
            model: dir.to_owned(),
            path: model_path,
        })
    }
}

/// Download instructions: source, destination and approximate size for every model.
pub fn where_text(models_dir: &Path, manifest: &Manifest) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Models directory: {}\n", models_dir.display());
    for model in &manifest.models {
        let size: u64 = manifest.files_of(&model.dir).map(|f| f.size).sum();
        let _ = writeln!(out, "{}  (about {})", model.dir, human_size(size));
        let _ = writeln!(out, "  source:      {}", model.url());
        let _ = writeln!(
            out,
            "  destination: {}",
            models_dir.join(&model.dir).display()
        );
        let _ = writeln!(out);
    }
    out.push_str(
        "Download every file of each repository, at the pinned revision, into its destination\n\
         folder. Then run `scry models verify`.\n",
    );
    out
}

/// Decimal size: `5 B`, `137.7 MB`, `1.92 GB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = "B";
    for u in UNITS {
        if value < 1000.0 {
            break;
        }
        value /= 1000.0;
        unit = u;
    }
    if value < 10.0 {
        format!("{value:.2} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}
