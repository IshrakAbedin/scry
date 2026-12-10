use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use scry::cli::{Cli, Command, models_cmd, parse_from, run};
use scry::doctor::{SystemProbes, build_report};
use scry::error::{Error, ExitStatus};
use scry::events::ProgressEvent;
use scry::models::{Manifest, resolve_models_dir};
use scry::ui::doctor::{render_plain, render_rich};
use scry::ui::json::{JsonRenderer, run_error_json};
use scry::ui::plain::PlainRenderer;
use scry::ui::rich::{RichOptions, RichRenderer, error_box};
use scry::ui::{Mode, Renderer, ReportStyle, TermInfo, choose_mode, color_enabled, pump};

fn main() -> ExitCode {
    let cli = match parse_from(std::env::args_os()) {
        Ok(cli) => cli,
        // Prints help/version (exit 0) or the usage error (exit 2).
        Err(err) => err.exit(),
    };
    init_logging(cli.global.verbose);
    let models_dir = models_dir(cli.global.models_dir.as_deref());

    let status = match cli.command {
        Some(Command::Models { action }) => {
            let style = report_style(&cli);
            match models_cmd::run(action, &models_dir, &mut std::io::stdout().lock(), style) {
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
            let style = report_style(&cli);
            if style.rich {
                print!("{}", render_rich(&report, style.color));
            } else {
                print!("{}", render_plain(&report));
            }
            report.exit_status()
        }
        None => run_documents(&cli, &models_dir),
    };
    ExitCode::from(status.code())
}

/// Diagnostics on stderr (AGENTS.md §8; D-44): warnings by default, `-v` info, `-vv` debug.
/// Never on stdout, which carries only document output.
fn init_logging(verbose: u8) {
    let level = match verbose {
        0 => tracing::Level::WARN,
        1 => tracing::Level::INFO,
        _ => tracing::Level::DEBUG,
    };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_target(false)
        .init();
}

/// Plain or rich for stdout reports; rich needs a VT-capable terminal (or `--progress rich`).
fn report_style(cli: &Cli) -> ReportStyle {
    let stdout = console::Term::stdout();
    let term = TermInfo {
        is_tty: stdout.is_term() && stdout.features().colors_supported(),
        width: None,
    };
    let no_color_env = std::env::var("NO_COLOR").ok();
    ReportStyle::choose(
        cli.global.progress,
        &term,
        cli.global.no_color,
        no_color_env.as_deref(),
    )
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
    let mut mode = choose_mode(cli.global.progress, cli.global.quiet, &term);
    // Rich mode redraws with escape sequences. On Windows this call also switches the console
    // to VT processing; where that is impossible (legacy consoles, TERM=dumb) use plain lines.
    // Log lines would tear the redrawn live area, so `-v` also switches rich mode to plain.
    if mode == Mode::Rich
        && (cli.global.verbose > 0 || !console::Term::stderr().features().colors_supported())
    {
        mode = Mode::Plain;
    }
    let no_color_env = std::env::var("NO_COLOR").ok();
    let color = color_enabled(mode, cli.global.no_color, no_color_env.as_deref());
    let (tx, rx) = mpsc::channel::<ProgressEvent>();
    let renderer = std::thread::spawn(move || {
        let mut renderer = make_renderer(mode, color, term);
        let tick = (mode == Mode::Rich).then_some(Duration::from_millis(SPINNER_TICK_MS));
        pump(&rx, renderer.as_mut(), tick);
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
        Err(err) if mode == Mode::Rich => {
            for line in error_box(
                "error",
                &err.to_string(),
                err.hint().as_deref(),
                term.columns(),
                color,
            ) {
                eprintln!("{line}");
            }
            err.exit_status()
        }
        Err(err) => report_error(&err),
    }
}

const SPINNER_TICK_MS: u64 = 80;

fn make_renderer(mode: Mode, color: bool, term: TermInfo) -> Box<dyn Renderer> {
    let version = env!("CARGO_PKG_VERSION");
    match mode {
        Mode::Quiet => Box::new(PlainRenderer::new(std::io::stderr(), true, version)),
        Mode::Plain => Box::new(PlainRenderer::new(std::io::stderr(), false, version)),
        Mode::Json => Box::new(JsonRenderer::new(std::io::stderr())),
        Mode::Rich => {
            let models = Manifest::builtin()
                .models
                .iter()
                .map(|m| format!("{} {}", m.dir, &m.revision[..m.revision.len().min(7)]))
                .collect();
            let options = RichOptions {
                version: version.to_owned(),
                models,
                color,
                width: term.columns(),
            };
            let start = Instant::now();
            Box::new(RichRenderer::new(
                std::io::stderr(),
                options,
                Box::new(move || start.elapsed()),
            ))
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
