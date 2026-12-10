use std::path::{Path, PathBuf};
use std::process::ExitCode;

use scry::cli::{Command, models_cmd, parse_from};
use scry::doctor::{SystemProbes, build_report};
use scry::error::ExitStatus;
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
        // Document parsing arrives in M5.
        None => not_implemented("document parsing"),
    };
    ExitCode::from(status.code())
}

fn not_implemented(what: &str) -> ExitStatus {
    eprintln!("scry: {what} is not implemented yet");
    ExitStatus::Failure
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
