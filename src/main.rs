use std::path::{Path, PathBuf};
use std::process::ExitCode;

use scry::cli::{Command, models_cmd, parse_from, run};
use scry::doctor::{SystemProbes, build_report};
use scry::error::{Error, ExitStatus};
use scry::events::{FileOutcome, ProgressEvent, ProgressSink};
use scry::models::resolve_models_dir;
use scry::ui::doctor::render_plain;

fn main() -> ExitCode {
    let cli = match parse_from(std::env::args_os()) {
        Ok(cli) => cli,
        // Prints help/version (exit 0) or the usage error (exit 2).
        Err(err) => err.exit(),
    };
    let models_dir = models_dir(cli.global.models_dir.as_deref());

    let status = match cli.command {
        Some(Command::Models { action }) => {
            match models_cmd::run(action, &models_dir, &mut std::io::stdout().lock()) {
                Ok(status) => status,
                Err(err) => {
                    eprintln!("scry: {err}");
                    ExitStatus::Failure
                }
            }
        }
        Some(Command::Doctor) => {
            let probes = SystemProbes {
                models_dir: models_dir.clone(),
            };
            let platform = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
            let report = build_report(&probes, &models_dir, env!("CARGO_PKG_VERSION"), &platform);
            print!("{}", render_plain(&report));
            report.exit_status()
        }
        None => {
            let sink = StderrReport {
                quiet: cli.global.quiet,
            };
            match run::run(&cli.run, &models_dir, &mut std::io::stdout().lock(), &sink) {
                Ok(status) => status,
                Err(err) => report_error(&err),
            }
        }
    };
    ExitCode::from(status.code())
}

fn report_error(err: &Error) -> ExitStatus {
    eprintln!("scry: {err}");
    if let Some(hint) = err.hint() {
        eprintln!("  {hint}");
    }
    err.exit_status()
}

/// Minimal progress reporting until the M6 renderers: failures always, notes unless `-q`.
/// Everything goes to stderr; stdout carries document output only.
struct StderrReport {
    quiet: bool,
}

impl ProgressSink for StderrReport {
    fn emit(&self, event: ProgressEvent) {
        match event {
            ProgressEvent::FileFinished {
                outcome: FileOutcome::Failed { message, hint },
                ..
            } => {
                eprintln!("scry: {message}");
                if let Some(hint) = hint {
                    eprintln!("  {hint}");
                }
            }
            ProgressEvent::Note { message } if !self.quiet => eprintln!("scry: note: {message}"),
            _ => {}
        }
    }
}

/// `--models-dir`, else `SCRY_MODELS_DIR`, else `models/` next to the binary. Debug builds
/// fall back to the repository's `models/` (DECISIONS.md D-18).
fn models_dir(flag: Option<&Path>) -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let dev_dir =
        cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("models"));
    resolve_models_dir(
        flag,
        std::env::var_os("SCRY_MODELS_DIR").as_deref(),
        &exe_dir,
        dev_dir.as_deref(),
    )
}
