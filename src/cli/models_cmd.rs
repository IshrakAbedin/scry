//! `scry models list|verify|where`, plain or rich (DECISIONS.md D-39).

use std::io::{self, Write};
use std::path::Path;

use crate::cli::ModelsAction;
use crate::error::ExitStatus;
use console::Style;

use crate::models::{FileStatus, Manifest, check, human_size, where_text};
use crate::ui::ReportStyle;

/// Run the `models` subcommand, writing its report to `out`.
/// `verify` exits with `MissingResources` when any file is missing or damaged.
pub fn run(
    action: ModelsAction,
    models_dir: &Path,
    out: &mut dyn Write,
    style: ReportStyle,
) -> io::Result<ExitStatus> {
    let paint = |text: &str, s: Style| {
        if style.color {
            s.force_styling(true).apply_to(text).to_string()
        } else {
            text.to_owned()
        }
    };
    let manifest = Manifest::builtin();
    if action == ModelsAction::Where {
        out.write_all(where_text(models_dir, &manifest).as_bytes())?;
        return Ok(ExitStatus::Success);
    }

    let verify = action == ModelsAction::Verify;
    let reports = check(models_dir, &manifest, verify);
    writeln!(
        out,
        "{} {}",
        paint("Models directory:", Style::new().bold()),
        models_dir.display()
    )?;
    let width = reports
        .iter()
        .map(|r| r.entry.path.len())
        .max()
        .unwrap_or(0);
    for report in &reports {
        let status = match &report.status {
            FileStatus::Missing => "missing".to_owned(),
            FileStatus::WrongSize { actual } => format!("wrong size ({})", human_size(*actual)),
            FileStatus::SizeOk => "present".to_owned(),
            FileStatus::Verified => "verified".to_owned(),
            FileStatus::HashMismatch { .. } => "sha256 mismatch".to_owned(),
            FileStatus::Unreadable { error } => format!("unreadable ({error})"),
        };
        let size = human_size(report.entry.size);
        if style.rich {
            let mark = match &report.status {
                FileStatus::SizeOk | FileStatus::Verified => paint("✓", Style::new().green()),
                _ => paint("✗", Style::new().red()),
            };
            let detail = paint(&format!("{size} · {status}"), Style::new().dim());
            writeln!(out, "  {mark} {:<width$}  {detail}", report.entry.path)?;
        } else {
            writeln!(
                out,
                "  {:<16} {:<width$}  {size}",
                status, report.entry.path
            )?;
        }
    }
    let all_ok = reports.iter().all(|r| r.status.is_ok());
    if !all_ok {
        let hint = "Run `scry models where` for download instructions.";
        writeln!(
            out,
            "\n{}",
            if style.rich {
                paint(hint, Style::new().dim())
            } else {
                hint.to_owned()
            }
        )?;
    }
    Ok(if verify && !all_ok {
        ExitStatus::MissingResources
    } else {
        ExitStatus::Success
    })
}
