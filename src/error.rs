//! Library error type and the process exit statuses of SPEC §4.

use std::path::PathBuf;

use crate::ingest::pdfium::PdfError;

/// Process exit status (SPEC §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitStatus {
    /// 0: everything succeeded.
    Success,
    /// 1: runtime failure.
    Failure,
    /// 2: invalid command-line usage.
    Usage,
    /// 3: some inputs failed, others succeeded.
    Partial,
    /// 4: model files or native libraries are missing.
    MissingResources,
    /// 5: `--device gpu` was requested but no usable GPU exists.
    GpuUnavailable,
}

impl ExitStatus {
    pub fn code(self) -> u8 {
        match self {
            ExitStatus::Success => 0,
            ExitStatus::Failure => 1,
            ExitStatus::Usage => 2,
            ExitStatus::Partial => 3,
            ExitStatus::MissingResources => 4,
            ExitStatus::GpuUnavailable => 5,
        }
    }

    /// Status for a run over several inputs, given how many succeeded and failed.
    pub fn for_batch(succeeded: usize, failed: usize) -> Self {
        match (succeeded, failed) {
            (_, 0) => ExitStatus::Success,
            (0, _) => ExitStatus::Failure,
            _ => ExitStatus::Partial,
        }
    }
}

/// Errors from the scry library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid usage: {0}")]
    Usage(String),
    #[error("model `{model}` not found at {}", path.display())]
    ModelMissing { model: String, path: PathBuf },
    #[error("no usable GPU: {reason}")]
    GpuUnavailable { reason: String },
    #[error("{}: {message}", path.display())]
    Input { path: PathBuf, message: String },
    #[error(transparent)]
    Pdf(#[from] PdfError),
    #[error("could not write {}: {message}", path.display())]
    Output { path: PathBuf, message: String },
    #[error("{stage} inference failed: {message}")]
    Inference {
        stage: &'static str,
        message: String,
    },
}

impl Error {
    pub fn exit_status(&self) -> ExitStatus {
        match self {
            Error::Usage(_) => ExitStatus::Usage,
            Error::ModelMissing { .. } | Error::Pdf(PdfError::LibraryNotFound { .. }) => {
                ExitStatus::MissingResources
            }
            Error::GpuUnavailable { .. } => ExitStatus::GpuUnavailable,
            Error::Input { .. }
            | Error::Output { .. }
            | Error::Pdf(_)
            | Error::Inference { .. } => ExitStatus::Failure,
        }
    }

    /// A one-line suggestion for the user, shown under the error (SPEC §5).
    pub fn hint(&self) -> Option<String> {
        match self {
            Error::ModelMissing { .. } => {
                Some("Run `scry models where` for download instructions.".into())
            }
            Error::Pdf(PdfError::LibraryNotFound { .. }) => {
                Some("Reinstall scry; the PDFium library ships next to the binary.".into())
            }
            Error::GpuUnavailable { .. } => {
                Some("Use `--device auto` to fall back to the CPU, or run `scry doctor`.".into())
            }
            Error::Usage(_) => Some("Run `scry --help` for usage.".into()),
            Error::Input { .. }
            | Error::Output { .. }
            | Error::Pdf(_)
            | Error::Inference { .. } => None,
        }
    }
}
