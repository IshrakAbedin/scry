//! Turning CLI inputs into a batch of files, and running a batch with per-file failures
//! (SPEC §2.1 and §4; DECISIONS.md D-23).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use image::ImageFormat;

use crate::error::{Error, ExitStatus};
use crate::events::{FileOutcome, ProgressEvent, ProgressSink};

/// What kind of document an input is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    Image,
    Pdf,
}

/// One file to process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputFile {
    pub path: PathBuf,
    pub kind: InputKind,
}

/// Extensions picked up when scanning directories (compared case-insensitively).
pub const SUPPORTED_EXTENSIONS: [&str; 8] =
    ["pdf", "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];

const UNSUPPORTED: &str = "not a supported input (PDF, PNG, JPEG, WebP, BMP or TIFF)";

/// Expand `inputs` into one entry per file, in order: explicit files as given, directory
/// contents sorted by name, depth first. A file reached twice is kept only the first time.
/// Problems with an input become an `Err` entry in its place; nothing is dropped silently,
/// except unsupported files found while scanning a directory.
pub fn discover(inputs: &[PathBuf], recursive: bool) -> Vec<Result<InputFile, Error>> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for input in inputs {
        if input.is_dir() {
            if !recursive {
                entries.push(Err(input_error(
                    input,
                    "is a directory; pass --recursive to process the files inside it",
                )));
                continue;
            }
            let mut found = Vec::new();
            if let Err(e) = walk(input, &mut found) {
                entries.push(Err(input_error(
                    input,
                    format!("could not read the directory: {e}"),
                )));
                continue;
            }
            if found.is_empty() {
                entries.push(Err(input_error(input, "contains no supported files")));
            }
            for file in found {
                if seen.insert(identity(&file.path)) {
                    entries.push(Ok(file));
                }
            }
        } else {
            match sniff(input) {
                Ok(kind) => {
                    if seen.insert(identity(input)) {
                        entries.push(Ok(InputFile {
                            path: input.clone(),
                            kind,
                        }));
                    }
                }
                Err(e) => entries.push(Err(e)),
            }
        }
    }
    entries
}

/// Depth-first, sorted by name. Symlinked directories are not followed (no loops).
fn walk(dir: &Path, found: &mut Vec<InputFile>) -> std::io::Result<()> {
    let mut children: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    children.sort_by_key(fs::DirEntry::file_name);
    for child in children {
        let path = child.path();
        let file_type = child.file_type()?;
        if file_type.is_dir() {
            walk(&path, found)?;
        } else if path.is_file()
            && let Some(kind) = kind_from_extension(&path)
        {
            found.push(InputFile { path, kind });
        }
    }
    Ok(())
}

fn kind_from_extension(path: &Path) -> Option<InputKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        None
    } else if ext == "pdf" {
        Some(InputKind::Pdf)
    } else {
        Some(InputKind::Image)
    }
}

/// Detect an explicit input's kind from its first bytes.
fn sniff(path: &Path) -> Result<InputKind, Error> {
    if !path.exists() {
        return Err(input_error(path, "does not exist"));
    }
    let mut head = Vec::with_capacity(1024);
    File::open(path)
        .and_then(|f| f.take(1024).read_to_end(&mut head))
        .map_err(|e| input_error(path, format!("could not read the file: {e}")))?;
    if head.is_empty() {
        return Err(input_error(path, "the file is empty"));
    }
    // PDF readers accept a header anywhere in the first 1024 bytes.
    if head.windows(5).any(|w| w == b"%PDF-") {
        return Ok(InputKind::Pdf);
    }
    match image::guess_format(&head) {
        Ok(
            ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::WebP
            | ImageFormat::Bmp
            | ImageFormat::Tiff,
        ) => Ok(InputKind::Image),
        _ => Err(input_error(path, UNSUPPORTED)),
    }
}

/// The same file reached by different spellings compares equal.
fn identity(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn input_error(path: &Path, message: impl Into<String>) -> Error {
    Error::Input {
        path: path.to_path_buf(),
        message: message.into(),
    }
}

/// Process every entry with `process`, continuing past per-file failures, and emit
/// `FileFinished` for each entry plus a final `RunFinished`.
///
/// Missing models or libraries (exit 4) and an unavailable GPU (exit 5) stop the batch: the
/// same failure would repeat for every file. Otherwise the exit status follows
/// `ExitStatus::for_batch`.
pub fn run_batch<S, F>(
    entries: Vec<Result<InputFile, Error>>,
    sink: &S,
    mut process: F,
) -> ExitStatus
where
    S: ProgressSink + ?Sized,
    F: FnMut(usize, &InputFile) -> Result<FileOutcome, Error>,
{
    let run_start = Instant::now();
    let (mut succeeded, mut failed) = (0, 0);
    let mut fatal = None;
    for (index, entry) in entries.into_iter().enumerate() {
        let start = Instant::now();
        let result = entry.and_then(|file| process(index, &file));
        let outcome = match result {
            Ok(outcome) => {
                succeeded += 1;
                outcome
            }
            Err(error) => {
                failed += 1;
                let status = error.exit_status();
                if matches!(
                    status,
                    ExitStatus::MissingResources | ExitStatus::GpuUnavailable
                ) {
                    fatal = Some(status);
                }
                FileOutcome::Failed {
                    message: error.to_string(),
                    hint: error.hint(),
                }
            }
        };
        sink.emit(ProgressEvent::FileFinished {
            file: index,
            outcome,
            elapsed: start.elapsed(),
        });
        if fatal.is_some() {
            break;
        }
    }
    sink.emit(ProgressEvent::RunFinished {
        succeeded,
        failed,
        elapsed: run_start.elapsed(),
    });
    fatal.unwrap_or_else(|| ExitStatus::for_batch(succeeded, failed))
}
