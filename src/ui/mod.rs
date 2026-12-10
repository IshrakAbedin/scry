//! Rendering progress events (SPEC §5; DECISIONS.md D-34). Renderers are driven only by
//! `ProgressEvent`s plus an injected clock (`tick`), and write to any `Write`, so every one
//! of them is snapshot-testable.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::cli::ProgressArg;

pub mod doctor;
pub mod format;
pub mod json;
pub mod plain;
pub mod rich;

use crate::events::ProgressEvent;

/// Below this many columns the rich renderer drops the step tree (SPEC §5).
pub const NARROW_WIDTH: u16 = 60;

/// Facts about the terminal stderr goes to. Detected once; injected in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermInfo {
    pub is_tty: bool,
    /// Columns, when known.
    pub width: Option<u16>,
}

impl TermInfo {
    /// The real stderr.
    pub fn detect() -> Self {
        let term = console::Term::stderr();
        Self {
            is_tty: term.is_term(),
            width: term.size_checked().map(|(_, cols)| cols),
        }
    }

    /// Columns to lay out for (80 when unknown).
    pub fn columns(&self) -> u16 {
        self.width.unwrap_or(80)
    }

    pub fn is_narrow(&self) -> bool {
        self.columns() < NARROW_WIDTH
    }
}

/// How progress is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Live status lines, step tree, progress bars, summary table (TTY).
    Rich,
    /// One line per event, no ANSI codes (pipes, CI).
    Plain,
    /// One JSON object per event (scripts).
    Json,
    /// Errors only (`-q`).
    Quiet,
}

/// `--progress` and `-q` against the terminal: `-q` silences everything except an explicit
/// `--progress json`; `auto` is rich on a TTY and plain otherwise.
pub fn choose_mode(progress: ProgressArg, quiet: bool, term: &TermInfo) -> Mode {
    match (progress, quiet) {
        (ProgressArg::Json, _) => Mode::Json,
        (_, true) => Mode::Quiet,
        (ProgressArg::Rich, false) => Mode::Rich,
        (ProgressArg::Plain, false) => Mode::Plain,
        (ProgressArg::Auto, false) if term.is_tty => Mode::Rich,
        (ProgressArg::Auto, false) => Mode::Plain,
    }
}

/// Colour only in rich mode, and never with `--no-color` or a non-empty `NO_COLOR`
/// (<https://no-color.org>).
pub fn color_enabled(mode: Mode, no_color_flag: bool, no_color_env: Option<&str>) -> bool {
    mode == Mode::Rich && !no_color_flag && no_color_env.is_none_or(str::is_empty)
}

/// Turns progress events into output (on stderr, for the real renderers).
pub trait Renderer {
    fn render(&mut self, event: &ProgressEvent);
    /// Called periodically while no event arrives, with the time since the run started
    /// (spinners, elapsed counters). Tests pass fixed times.
    fn tick(&mut self, _now: Duration) {}
    /// Called once after the last event (flush, final summary, restore the cursor).
    fn finish(&mut self) {}
}

/// Feed every event from `events` to `renderer` until all senders are dropped, then finish.
/// With `tick_every`, the renderer is also ticked whenever that long passes without events.
pub fn pump(
    events: &mpsc::Receiver<ProgressEvent>,
    renderer: &mut dyn Renderer,
    tick_every: Option<Duration>,
) {
    let start = Instant::now();
    match tick_every {
        None => events.iter().for_each(|event| renderer.render(&event)),
        Some(interval) => loop {
            match events.recv_timeout(interval) {
                Ok(event) => renderer.render(&event),
                Err(mpsc::RecvTimeoutError::Timeout) => renderer.tick(start.elapsed()),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        },
    }
    renderer.finish();
}

/// Renders nothing (`--quiet`, and tests that do not care).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopRenderer;

impl Renderer for NoopRenderer {
    fn render(&mut self, _event: &ProgressEvent) {}
}

/// Keeps every event, for tests.
#[derive(Debug, Default, Clone)]
pub struct RecordingRenderer {
    pub events: Vec<ProgressEvent>,
    pub ticks: usize,
    pub finished: bool,
}

impl Renderer for RecordingRenderer {
    fn render(&mut self, event: &ProgressEvent) {
        self.events.push(event.clone());
    }

    fn tick(&mut self, _now: Duration) {
        self.ticks += 1;
    }

    fn finish(&mut self) {
        self.finished = true;
    }
}

/// How a stdout report (`scry doctor`, `scry models`) is drawn (DECISIONS.md D-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportStyle {
    /// Unicode symbols (✓ ! ✗) instead of ASCII tags.
    pub rich: bool,
    pub color: bool,
}

impl ReportStyle {
    /// ASCII tags, no colour: pipes, CI, `--progress plain|json`.
    pub const PLAIN: Self = Self {
        rich: false,
        color: false,
    };

    /// Same rules as the progress mode, applied to stdout: rich on a terminal or with
    /// `--progress rich`; colour per `color_enabled`.
    pub fn choose(
        progress: ProgressArg,
        stdout: &TermInfo,
        no_color_flag: bool,
        no_color_env: Option<&str>,
    ) -> Self {
        let mode = choose_mode(progress, false, stdout);
        Self {
            rich: mode == Mode::Rich,
            color: color_enabled(mode, no_color_flag, no_color_env),
        }
    }
}
