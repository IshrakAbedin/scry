//! Rendering of the `doctor` report: plain (ASCII tags, no colours; CI and pipes) or rich
//! (✓ ! ✗ symbols, optional colour; DECISIONS.md D-39). Both share one layout.

use std::fmt::Write as _;

use console::Style;

use crate::device::{GpuCandidate, MIN_COMPUTE_CAPABILITY, gpu_usability};
use crate::doctor::{DoctorReport, LibraryStatus};
use crate::models::{FileStatus, human_size};

/// The status of one checklist line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tag {
    Ok,
    Warn,
    Missing,
    Bad,
    /// An explanatory line under the others.
    Info,
}

use Tag::{Bad as BAD, Info, Missing as MISSING, Ok as OK, Warn as WARN};

#[derive(Debug, Clone, Copy)]
struct Look {
    rich: bool,
    color: bool,
}

impl Look {
    fn paint(self, text: &str, style: Style) -> String {
        if self.color {
            style.force_styling(true).apply_to(text).to_string()
        } else {
            text.to_owned()
        }
    }

    fn tag(self, tag: Tag) -> String {
        if !self.rich {
            let text = match tag {
                OK => "ok",
                WARN => "--",
                MISSING => "MISSING",
                BAD => "BAD",
                Info => "",
            };
            return format!("{text:<8}");
        }
        match tag {
            OK => self.paint("✓", Style::new().green()),
            WARN => self.paint("!", Style::new().yellow()),
            MISSING | BAD => self.paint("✗", Style::new().red()),
            Info => " ".to_owned(),
        }
    }

    fn line(self, out: &mut String, tag: Tag, text: &str) {
        let text = if tag == Info && self.rich {
            self.paint(text, Style::new().dim())
        } else {
            text.to_owned()
        };
        let _ = writeln!(out, "  {} {text}", self.tag(tag));
    }

    fn heading(self, text: &str) -> String {
        self.paint(text, Style::new().bold())
    }
}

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

/// ASCII tags and no colour.
pub fn render_plain(report: &DoctorReport) -> String {
    render(
        report,
        Look {
            rich: false,
            color: false,
        },
    )
}

/// ✓ ! ✗ symbols, with colour when `color` is set.
pub fn render_rich(report: &DoctorReport, color: bool) -> String {
    render(report, Look { rich: true, color })
}

fn render(report: &DoctorReport, look: Look) -> String {
    let mut out = String::new();
    let line = |out: &mut String, tag: Tag, text: &str| look.line(out, tag, text);

    let _ = writeln!(
        out,
        "{} {} ({})\n",
        look.heading("scry"),
        report.version,
        report.platform
    );

    let _ = writeln!(out, "{}", look.heading("Devices"));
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
    line(&mut out, Info, &auto);

    let _ = writeln!(out, "\n{}", look.heading("Libraries"));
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

    let _ = writeln!(
        out,
        "\n{} ({})",
        look.heading("Models"),
        report.models_dir.display()
    );
    let width = report
        .models
        .iter()
        .map(|r| r.entry.path.len())
        .max()
        .unwrap_or(0);
    for file in &report.models {
        let (tag, note) = match &file.status {
            FileStatus::SizeOk | FileStatus::Verified => (OK, String::new()),
            // Rich has one ✗ for missing and damaged files, so it says which.
            FileStatus::Missing if look.rich => (MISSING, " (missing)".to_owned()),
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
        Info,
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
    let (ok_mark, bad_mark) = if look.rich {
        (
            format!("{} ", look.paint("✓", Style::new().green())),
            format!("{} ", look.paint("✗", Style::new().red())),
        )
    } else {
        (String::new(), String::new())
    };
    if problems.is_empty() {
        let _ = writeln!(out, "\n{ok_mark}{}", look.heading("Ready."));
    } else {
        let _ = writeln!(
            out,
            "\n{bad_mark}{}",
            look.heading(&format!("Not ready: {}.", problems.join("; ")))
        );
        let hint = |out: &mut String, text: &str| {
            let _ = writeln!(out, "  {}", look.paint(text, Style::new().dim()));
        };
        if report.missing_model_files() > 0 {
            hint(
                &mut out,
                "Run `scry models where` for download instructions.",
            );
        }
        if matches!(report.pdfium, LibraryStatus::Missing { .. }) {
            hint(
                &mut out,
                "Reinstall scry; the PDFium library ships next to the binary.",
            );
        }
    }
    out
}
