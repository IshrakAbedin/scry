use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;

use scry::cli::{Cli, Command, models_cmd, parse_from, run};
use scry::doctor::{SystemProbes, build_report};
use scry::error::{Error, ExitStatus};
use scry::events::ProgressEvent;
use scry::models::resolve_models_dir;
use scry::ui::doctor::render_plain;
use scry::ui::json::{JsonRenderer, run_error_json};
use scry::ui::plain::PlainRenderer;
use scry::ui::{Mode, Renderer, TermInfo, choose_mode, pump};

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
        None => run_documents(&cli, &models_dir),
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

/// Run the document pipeline on the main thread while a renderer thread draws its
/// progress events on stderr (DECISIONS.md D-35). Run-level errors are printed after the
/// renderer has finished, so the two never interleave.
fn run_documents(cli: &Cli, models_dir: &Path) -> ExitStatus {
    let term = TermInfo::detect();
    let mode = choose_mode(cli.global.progress, cli.global.quiet, &term);
    let (tx, rx) = mpsc::channel::<ProgressEvent>();
    let renderer = std::thread::spawn(move || {
        let mut renderer = make_renderer(mode);
        pump(&rx, renderer.as_mut(), None);
    });
    let result = run::run(&cli.run, models_dir, &mut std::io::stdout().lock(), &tx);
    drop(tx);
    // A panicking renderer must not hide the run's result.
    let _ = renderer.join();
    match result {
        Ok(status) => status,
        Err(err) if mode == Mode::Json => {
            eprintln!("{}", run_error_json(&err));
            err.exit_status()
        }
        Err(err) => report_error(&err),
    }
}

fn make_renderer(mode: Mode) -> Box<dyn Renderer> {
    let version = env!("CARGO_PKG_VERSION");
    match mode {
        Mode::Quiet => Box::new(PlainRenderer::new(std::io::stderr(), true, version)),
        Mode::Json => Box::new(JsonRenderer::new(std::io::stderr())),
        // The rich renderer (T6.4) replaces this.
        Mode::Rich | Mode::Plain => Box::new(PlainRenderer::new(std::io::stderr(), false, version)),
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
