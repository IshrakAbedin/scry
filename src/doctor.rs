//! `scry doctor`: an environment report built from probes (SPEC §5).
//!
//! Probing sits behind `DoctorProbes`, so the report (and its rendering) can be tested with
//! fakes. Model files are checked for presence and size only: hashing gigabytes would make
//! `doctor` slow, and `scry models verify` does that (DECISIONS.md D-19).

use std::path::{Path, PathBuf};

use crate::device::{Probes, Requested, StagePlan, select};
use crate::error::ExitStatus;
use crate::ingest::pdfium::{self, PdfError};
use crate::models::{FileReport, Manifest, check};

/// Whether a native library was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryStatus {
    Found { path: PathBuf },
    Missing { searched: Vec<PathBuf> },
}

/// What `doctor` asks the machine.
pub trait DoctorProbes {
    fn gpus(&self) -> Probes;
    fn pdfium(&self) -> LibraryStatus;
    fn models(&self) -> Vec<FileReport>;
}

/// The real probes.
#[derive(Debug, Clone)]
pub struct SystemProbes {
    pub models_dir: PathBuf,
}

impl DoctorProbes for SystemProbes {
    fn gpus(&self) -> Probes {
        crate::device::probe_system()
    }

    fn pdfium(&self) -> LibraryStatus {
        match pdfium::locate() {
            Ok(path) => LibraryStatus::Found { path },
            Err(PdfError::LibraryNotFound { searched }) => LibraryStatus::Missing { searched },
            Err(_) => LibraryStatus::Missing { searched: vec![] },
        }
    }

    fn models(&self) -> Vec<FileReport> {
        check(&self.models_dir, &Manifest::builtin(), false)
    }
}

/// Everything `doctor` reports.
#[derive(Debug, Clone, PartialEq)]
pub struct DoctorReport {
    pub version: String,
    pub platform: String,
    pub gpus: Probes,
    /// What `--device auto` would choose.
    pub auto_plan: StagePlan,
    pub pdfium: LibraryStatus,
    pub models_dir: PathBuf,
    pub models: Vec<FileReport>,
}

impl DoctorReport {
    pub fn missing_model_files(&self) -> usize {
        self.models.iter().filter(|r| !r.status.is_ok()).count()
    }

    /// Ready for a CPU run: PDFium and every model file present. A missing GPU is not a failure.
    pub fn exit_status(&self) -> ExitStatus {
        let pdfium_ok = matches!(self.pdfium, LibraryStatus::Found { .. });
        if pdfium_ok && self.missing_model_files() == 0 {
            ExitStatus::Success
        } else {
            ExitStatus::MissingResources
        }
    }
}

pub fn build_report(
    probes: &dyn DoctorProbes,
    models_dir: &Path,
    version: &str,
    platform: &str,
) -> DoctorReport {
    let gpus = probes.gpus();
    // Selection with `auto` never fails; it falls back to the CPU with a reason.
    let auto_plan = select(Requested::Auto, &gpus).unwrap_or_else(|e| StagePlan {
        layout: crate::device::Device::Cpu,
        recognize: crate::device::Device::Cpu,
        cpu_reason: Some(e.to_string()),
    });
    DoctorReport {
        version: version.to_owned(),
        platform: platform.to_owned(),
        gpus,
        auto_plan,
        pdfium: probes.pdfium(),
        models_dir: models_dir.to_path_buf(),
        models: probes.models(),
    }
}
