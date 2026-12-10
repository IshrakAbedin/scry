//! Plain-text rendering of the `doctor` report: ASCII only, no colours (CI and pipes).
//! The rich rendering comes in T6.6.

use std::fmt::Write as _;

use crate::device::{GpuCandidate, MIN_COMPUTE_CAPABILITY, gpu_usability};
use crate::doctor::{DoctorReport, LibraryStatus};
use crate::models::{FileStatus, human_size};

const OK: &str = "ok";
const WARN: &str = "--";
const MISSING: &str = "MISSING";
const BAD: &str = "BAD";

/// Why a GPU is unusable, without repeating what its label already says.
fn gpu_problem(gpu: &GpuCandidate) -> String {
    match gpu {
        GpuCandidate::Cuda { init: Err(e), .. } | GpuCandidate::Metal { init: Err(e), .. } => {
            e.clone()
        }
        GpuCandidate::Cuda { .. } => {
            let (major, minor) = MIN_COMPUTE_CAPABILITY;
            format!("needs {major}.{minor} or newer")
        }
        GpuCandidate::Metal { .. } => "not usable".to_owned(),
    }
}

pub fn render_plain(report: &DoctorReport) -> String {
    let mut out = String::new();
    let line = |out: &mut String, tag: &str, text: &str| {
        let _ = writeln!(out, "  {tag:<8} {text}");
    };

    let _ = writeln!(out, "scry {} ({})\n", report.version, report.platform);

    out.push_str("Devices\n");
    line(&mut out, OK, "CPU");
    if report.gpus.gpus.is_empty() {
        let reason = report
            .auto_plan
            .cpu_reason
            .as_deref()
            .unwrap_or("none found");
        line(&mut out, WARN, &format!("GPU: {reason}"));
    }
    for gpu in &report.gpus.gpus {
        let label = match gpu {
            GpuCandidate::Cuda {
                ordinal,
                name,
                compute_capability: (major, minor),
                ..
            } => format!("CUDA {ordinal}: {name} (compute capability {major}.{minor})"),
            GpuCandidate::Metal { name, .. } => format!("Metal: {name}"),
        };
        if gpu_usability(gpu).is_ok() {
            line(&mut out, OK, &label);
        } else {
            line(&mut out, WARN, &format!("{label}: {}", gpu_problem(gpu)));
        }
    }
    let auto = match &report.auto_plan.cpu_reason {
        None => format!("--device auto uses {}", report.auto_plan.recognize),
        Some(_) => "--device auto uses CPU".to_owned(),
    };
    line(&mut out, "", &auto);

    out.push_str("\nLibraries\n");
    match &report.pdfium {
        LibraryStatus::Found { path } => line(&mut out, OK, &format!("PDFium: {}", path.display())),
        LibraryStatus::Missing { searched } => {
            let places: Vec<String> = searched.iter().map(|p| p.display().to_string()).collect();
            line(
                &mut out,
                MISSING,
                &format!("PDFium: not found (looked in: {})", places.join(", ")),
            );
        }
    }

    let _ = writeln!(out, "\nModels ({})", report.models_dir.display());
    let width = report
        .models
        .iter()
        .map(|r| r.entry.path.len())
        .max()
        .unwrap_or(0);
    for file in &report.models {
        let (tag, note) = match &file.status {
            FileStatus::SizeOk | FileStatus::Verified => (OK, String::new()),
            FileStatus::Missing => (MISSING, String::new()),
            FileStatus::WrongSize { actual } => {
                (BAD, format!(" (wrong size: {})", human_size(*actual)))
            }
            FileStatus::HashMismatch { .. } => (BAD, " (sha256 mismatch)".to_owned()),
            FileStatus::Unreadable { error } => (BAD, format!(" ({error})")),
        };
        line(
            &mut out,
            tag,
            &format!(
                "{:<width$}  {}{note}",
                file.entry.path,
                human_size(file.entry.size)
            ),
        );
    }
    line(
        &mut out,
        "",
        "sha256 is not checked here; run `scry models verify`.",
    );

    let mut problems = Vec::new();
    if matches!(report.pdfium, LibraryStatus::Missing { .. }) {
        problems.push("PDFium library missing".to_owned());
    }
    match report.missing_model_files() {
        0 => {}
        1 => problems.push("1 model file missing or incomplete".to_owned()),
        n => problems.push(format!("{n} model files missing or incomplete")),
    }
    if problems.is_empty() {
        out.push_str("\nReady.\n");
    } else {
        let _ = writeln!(out, "\nNot ready: {}.", problems.join("; "));
        if report.missing_model_files() > 0 {
            out.push_str("  Run `scry models where` for download instructions.\n");
        }
        if matches!(report.pdfium, LibraryStatus::Missing { .. }) {
            out.push_str("  Reinstall scry; the PDFium library ships next to the binary.\n");
        }
    }
    out
}
