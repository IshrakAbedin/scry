//! `scry models list|verify|where` (plain text; the rich rendering comes in T6.6).

use std::io::{self, Write};
use std::path::Path;

use crate::cli::ModelsAction;
use crate::error::ExitStatus;
use crate::models::{FileStatus, Manifest, check, human_size, where_text};

/// Run the `models` subcommand, writing its report to `out`.
/// `verify` exits with `MissingResources` when any file is missing or damaged.
pub fn run(action: ModelsAction, models_dir: &Path, out: &mut dyn Write) -> io::Result<ExitStatus> {
    let manifest = Manifest::builtin();
    if action == ModelsAction::Where {
        out.write_all(where_text(models_dir, &manifest).as_bytes())?;
        return Ok(ExitStatus::Success);
    }

    let verify = action == ModelsAction::Verify;
    let reports = check(models_dir, &manifest, verify);
    writeln!(out, "Models directory: {}", models_dir.display())?;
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
        writeln!(
            out,
            "  {:<16} {:<width$}  {}",
            status,
            report.entry.path,
            human_size(report.entry.size)
        )?;
    }
    let all_ok = reports.iter().all(|r| r.status.is_ok());
    if !all_ok {
        writeln!(out, "\nRun `scry models where` for download instructions.")?;
    }
    Ok(if verify && !all_ok {
        ExitStatus::MissingResources
    } else {
        ExitStatus::Success
    })
}
