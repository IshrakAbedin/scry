//! The rich renderer (SPEC §5; DECISIONS.md D-37): committed lines (header, notes, one ✓/✗
//! line per file) plus a live area (spinner status line with a page bar, and a `⎿` step tree
//! for the current page) that is redrawn in place. Time comes from an injected clock, so
//! every frame is deterministic in tests.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use console::{Style, measure_text_width, truncate_str};

use crate::device::Device;
use crate::events::{FileOutcome, ProgressEvent, Step};
use crate::ui::Renderer;
use crate::ui::format::{count, format_duration, show_path};

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_FRAME: u128 = 80;
const BAR_WIDTH: usize = 20;
/// Indent of the step tree, under the status line's text.
const TREE: &str = "  ⎿ ";

/// What the rich renderer needs to know up front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichOptions {
    pub version: String,
    /// Model names with short revisions, for the header.
    pub models: Vec<String>,
    pub color: bool,
    /// Terminal columns; under `NARROW_WIDTH` the step tree is dropped.
    pub width: u16,
}

#[derive(Debug, Clone, PartialEq)]
enum StepState {
    Running,
    Done(Duration),
}

#[derive(Debug, Clone)]
struct StepView {
    step: Step,
    state: StepState,
}

#[derive(Debug)]
struct FileView {
    path: PathBuf,
    pages: u32,
    pages_done: u32,
    started: Duration,
    page: Option<u32>,
    steps: Vec<StepView>,
    regions: Option<u32>,
    recognized: (u32, u32),
}

pub type Clock = Box<dyn Fn() -> Duration + Send>;

pub struct RichRenderer<W: Write> {
    out: W,
    opts: RichOptions,
    clock: Clock,
    now: Duration,
    file: Option<FileView>,
    live_lines: usize,
    /// Finished files, for the summary table.
    rows: Vec<Row>,
}

#[derive(Debug, Clone)]
struct Row {
    path: String,
    pages: u32,
    regions: u32,
    elapsed: Duration,
    output: String,
}

impl<W: Write> std::fmt::Debug for RichRenderer<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RichRenderer")
            .field("opts", &self.opts)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

fn device_name(device: Device) -> String {
    device.to_string()
}

impl<W: Write> RichRenderer<W> {
    pub fn new(out: W, opts: RichOptions, clock: Clock) -> Self {
        Self {
            out,
            opts,
            clock,
            now: Duration::ZERO,
            file: None,
            live_lines: 0,
            rows: Vec::new(),
        }
    }

    fn paint(&self, text: &str, style: Style) -> String {
        if self.opts.color {
            style.force_styling(true).apply_to(text).to_string()
        } else {
            text.to_owned()
        }
    }

    fn dim(&self, text: &str) -> String {
        self.paint(text, Style::new().dim())
    }

    fn spinner(&self) -> String {
        let frame = (self.now.as_millis() / SPINNER_FRAME) as usize % SPINNER.len();
        self.paint(SPINNER[frame], Style::new().cyan())
    }

    fn bar(&self, done: u32, total: u32) -> String {
        let filled = if total == 0 {
            0
        } else {
            (done.min(total) as usize * BAR_WIDTH) / total as usize
        };
        format!(
            "{}{}",
            self.paint(&"━".repeat(filled), Style::new().cyan()),
            self.dim(&"─".repeat(BAR_WIDTH - filled))
        )
    }

    /// Usable columns for live lines: one spare, so a full line never triggers the terminal's
    /// auto-wrap (which would break the cursor-up redraw).
    fn line_width(&self) -> usize {
        usize::from(self.opts.width.saturating_sub(1)).max(10)
    }

    fn is_narrow(&self) -> bool {
        self.opts.width < crate::ui::NARROW_WIDTH
    }

    /// The live area: a status line, then (unless narrow) the current page's step tree.
    fn live(&self) -> Vec<String> {
        let Some(file) = &self.file else {
            return Vec::new();
        };
        let elapsed = format_duration(self.now.saturating_sub(file.started));
        // Narrow terminals drop the bar; a long path is shortened from the left so the counts
        // and the time stay visible.
        let bar = if self.is_narrow() {
            String::new()
        } else {
            format!(" {}", self.bar(file.pages_done, file.pages))
        };
        let tail = format!(
            "{bar} {}/{} {} {}",
            file.pages_done,
            count(file.pages, "page"),
            self.dim("·"),
            self.dim(&elapsed)
        );
        let room = self
            .line_width()
            .saturating_sub(measure_text_width(&tail) + 2)
            .max(8);
        let status = format!(
            "{} {}{tail}",
            self.spinner(),
            shorten_left(&show_path(&file.path), room)
        );
        let mut lines = vec![status];
        if self.is_narrow() {
            return lines;
        }
        let Some(page) = file.page else {
            return lines;
        };
        let pages = file.pages;
        for view in &file.steps {
            let line = match (&view.state, view.step) {
                (StepState::Running, Step::Recognize) => {
                    let (done, total) = file.recognized;
                    format!(
                        "{} recognizing {done}/{total} {}",
                        self.spinner(),
                        self.bar(done, total)
                    )
                }
                (StepState::Running, step) => {
                    format!("{} {}", self.spinner(), running_label(step, page, pages))
                }
                (StepState::Done(took), step) => format!(
                    "{} {} {} {}",
                    self.paint("✓", Style::new().green()),
                    done_label(step, page, pages, file.regions, file.recognized.0),
                    self.dim("·"),
                    self.dim(&format_duration(*took))
                ),
            };
            lines.push(format!("{}{line}", self.dim(TREE)));
        }
        lines
    }

    /// Erase the live area, print `committed` lines permanently, and draw the live area again.
    fn redraw(&mut self, committed: &[String]) {
        let mut buf = String::new();
        if self.live_lines > 0 {
            buf.push_str(&format!("\u{1b}[{}A\r\u{1b}[J", self.live_lines));
        }
        for line in committed {
            buf.push_str(line);
            buf.push('\n');
        }
        let width = self.line_width();
        let live = self.live();
        for line in &live {
            if measure_text_width(line) > width {
                buf.push_str(&truncate_str(line, width, "…"));
            } else {
                buf.push_str(line);
            }
            buf.push('\n');
        }
        self.live_lines = live.len();
        let _ = self.out.write_all(buf.as_bytes());
        let _ = self.out.flush();
    }

    fn committed_for(&mut self, event: &ProgressEvent) -> Vec<String> {
        match event {
            ProgressEvent::RunStarted {
                layout_device,
                recognize_device,
                ..
            } => {
                let devices = if layout_device == recognize_device {
                    device_name(*layout_device)
                } else {
                    format!(
                        "layout {} · recognition {}",
                        device_name(*layout_device),
                        device_name(*recognize_device)
                    )
                };
                let mut lines = vec![format!(
                    "{} {} {}",
                    self.paint("scry", Style::new().bold()),
                    self.opts.version,
                    self.dim(&format!("· {devices}"))
                )];
                if !self.opts.models.is_empty() {
                    lines.push(self.dim(&format!("  {}", self.opts.models.join(" · "))));
                }
                lines
            }
            ProgressEvent::Note { message } => {
                vec![format!(
                    "  {} {}",
                    self.paint("note:", Style::new().yellow()),
                    self.dim(message)
                )]
            }
            ProgressEvent::FileFinished {
                outcome, elapsed, ..
            } => {
                let path = self.file.take().map(|f| show_path(&f.path));
                match outcome {
                    FileOutcome::Done {
                        output,
                        pages,
                        regions,
                    } => {
                        let target = output.as_deref().map_or("stdout".to_owned(), show_path);
                        self.rows.push(Row {
                            path: path.clone().unwrap_or_default(),
                            pages: *pages,
                            regions: *regions,
                            elapsed: *elapsed,
                            output: target.clone(),
                        });
                        vec![format!(
                            "{} {} {} {}, {} → {} {}",
                            self.paint("✓", Style::new().green()),
                            path.unwrap_or_default(),
                            self.dim("·"),
                            count(*pages, "page"),
                            count(*regions, "region"),
                            target,
                            self.dim(&format!("· {}", format_duration(*elapsed)))
                        )]
                    }
                    FileOutcome::Failed { message, hint } => error_box(
                        "failed",
                        message,
                        hint.as_deref(),
                        self.opts.width,
                        self.opts.color,
                    ),
                }
            }
            ProgressEvent::RunFinished {
                succeeded,
                failed,
                elapsed,
            } => self.summary(*succeeded, *failed, *elapsed),
            _ => Vec::new(),
        }
    }

    /// The end-of-run summary: a table of finished files with a total row, or (narrow, or
    /// too wide for the terminal) a single totals line.
    fn summary(&self, succeeded: usize, failed: usize, elapsed: Duration) -> Vec<String> {
        let pages: u32 = self.rows.iter().map(|r| r.pages).sum();
        let regions: u32 = self.rows.iter().map(|r| r.regions).sum();
        let files = format!(
            "{succeeded} of {} done",
            count((succeeded + failed) as u64, "file")
        );
        let totals = format!(
            "{}, {} in {} ({} pages/s); {files}",
            count(pages, "page"),
            count(regions, "region"),
            format_duration(elapsed),
            pages_per_second(pages, elapsed)
        );
        if self.rows.is_empty() || self.is_narrow() {
            return vec![self.dim(&totals)];
        }
        let header = ["File", "Pages", "Regions", "Time", "Pages/s", "Output"];
        let mut cells: Vec<[String; 6]> = self
            .rows
            .iter()
            .map(|r| {
                [
                    r.path.clone(),
                    r.pages.to_string(),
                    r.regions.to_string(),
                    format_duration(r.elapsed),
                    pages_per_second(r.pages, r.elapsed),
                    r.output.clone(),
                ]
            })
            .collect();
        let total = [
            "Total".to_owned(),
            pages.to_string(),
            regions.to_string(),
            format_duration(elapsed),
            pages_per_second(pages, elapsed),
            files,
        ];
        let mut widths = header.map(measure_text_width);
        for row in cells.iter().chain(std::iter::once(&total)) {
            for (w, cell) in widths.iter_mut().zip(row) {
                *w = (*w).max(measure_text_width(cell));
            }
        }
        let gap = 2;
        let table_width = 2 + widths.iter().sum::<usize>() + gap * (widths.len() - 1);
        if table_width > self.line_width() {
            return vec![self.dim(&totals)];
        }
        let format_row = |row: &[String; 6]| {
            let mut line = String::from("  ");
            for (i, (cell, w)) in row.iter().zip(widths).enumerate() {
                let pad = " ".repeat(w - measure_text_width(cell));
                // Numbers are right-aligned; text columns left-aligned.
                if (1..=4).contains(&i) {
                    line.push_str(&pad);
                    line.push_str(cell);
                } else {
                    line.push_str(cell);
                    if i + 1 < row.len() {
                        line.push_str(&pad);
                    }
                }
                if i + 1 < row.len() {
                    line.push_str(&" ".repeat(gap));
                }
            }
            line
        };
        let rule = format!("  {}", "─".repeat(table_width - 2));
        let mut lines = vec![String::new()];
        lines.push(self.paint(&format_row(&header.map(str::to_owned)), Style::new().bold()));
        lines.push(self.dim(&rule));
        lines.extend(cells.drain(..).map(|row| format_row(&row)));
        lines.push(self.dim(&rule));
        lines.push(format_row(&total));
        lines
    }

    fn update_state(&mut self, event: &ProgressEvent) {
        let now = self.now;
        match event {
            ProgressEvent::FileStarted { path, pages, .. } => {
                self.file = Some(FileView {
                    path: path.clone(),
                    pages: *pages,
                    pages_done: 0,
                    started: now,
                    page: None,
                    steps: Vec::new(),
                    regions: None,
                    recognized: (0, 0),
                });
            }
            ProgressEvent::StepStarted { page, step, .. } => {
                if let Some(file) = &mut self.file {
                    if file.page != Some(*page) {
                        file.page = Some(*page);
                        file.steps.clear();
                        file.regions = None;
                        file.recognized = (0, 0);
                    }
                    file.steps.push(StepView {
                        step: *step,
                        state: StepState::Running,
                    });
                }
            }
            ProgressEvent::StepFinished { step, elapsed, .. } => {
                if let Some(file) = &mut self.file {
                    if let Some(view) = file.steps.iter_mut().rev().find(|v| v.step == *step) {
                        view.state = StepState::Done(*elapsed);
                    }
                    if *step == Step::Assemble {
                        file.pages_done += 1;
                        file.page = None;
                        file.steps.clear();
                    }
                }
            }
            ProgressEvent::LayoutFound { regions, .. } => {
                if let Some(file) = &mut self.file {
                    file.regions = Some(*regions);
                }
            }
            ProgressEvent::RegionRecognized { done, total, .. } => {
                if let Some(file) = &mut self.file {
                    file.recognized = (*done, *total);
                }
            }
            _ => {}
        }
    }
}

/// Pages per second, formatted for the summary: two decimals under 10, one above; `—` when
/// no time has passed.
pub fn pages_per_second(pages: u32, elapsed: Duration) -> String {
    let secs = elapsed.as_secs_f64();
    if secs <= 0.0 {
        return "—".to_owned();
    }
    let rate = f64::from(pages) / secs;
    if rate < 10.0 {
        format!("{rate:.2}")
    } else {
        format!("{rate:.1}")
    }
}

/// Widest an error box gets, so it stays short on wide terminals.
const BOX_MAX: usize = 80;

/// A short boxed error with an optional hint (SPEC §5), as lines narrower than `width`. Under
/// `NARROW_WIDTH` columns it is `✗ message` and an indented hint, without a box.
pub fn error_box(
    title: &str,
    message: &str,
    hint: Option<&str>,
    width: u16,
    color: bool,
) -> Vec<String> {
    let paint = |text: &str, style: Style| {
        if color {
            style.force_styling(true).apply_to(text).to_string()
        } else {
            text.to_owned()
        }
    };
    let red = Style::new().red();
    if width < crate::ui::NARROW_WIDTH {
        let mut lines = vec![format!("{} {message}", paint("✗", red.clone()))];
        if let Some(hint) = hint {
            lines.push(paint(&format!("  {hint}"), Style::new().dim()));
        }
        return lines;
    }
    // Box width (borders included): at most width − 1 and BOX_MAX, at least what the title
    // needs; text is wrapped to the inside.
    let outer = usize::from(width).saturating_sub(1).min(BOX_MAX);
    let inner = outer - 4;
    let mut body: Vec<(String, bool)> = wrap(message, inner)
        .into_iter()
        .map(|l| (l, false))
        .collect();
    if let Some(hint) = hint {
        body.push((String::new(), false));
        body.extend(
            wrap(&format!("hint: {hint}"), inner)
                .into_iter()
                .map(|l| (l, true)),
        );
    }
    let used = body
        .iter()
        .map(|(l, _)| measure_text_width(l))
        .max()
        .unwrap_or(0);
    let inner = used.max(measure_text_width(title) + 4).min(inner);
    let top_fill = inner + 2 - measure_text_width(title) - 3;
    let mut lines = vec![paint(
        &format!("╭─ ✗ {title} {}╮", "─".repeat(top_fill.saturating_sub(2))),
        red.clone(),
    )];
    for (line, is_hint) in body {
        let pad = " ".repeat(inner - measure_text_width(&line));
        let text = if is_hint {
            paint(&line, Style::new().dim())
        } else {
            line
        };
        lines.push(format!(
            "{} {text}{pad} {}",
            paint("│", red.clone()),
            paint("│", red.clone())
        ));
    }
    lines.push(paint(&format!("╰{}╯", "─".repeat(inner + 2)), red));
    lines
}

/// Greedy word wrap to `width` columns; words longer than the width are split.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_owned();
        while measure_text_width(&word) > width {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            let head: String = word.chars().take(width).collect();
            word = word.chars().skip(width).collect();
            lines.push(head);
        }
        if line.is_empty() {
            line = word;
        } else if measure_text_width(&line) + 1 + measure_text_width(&word) <= width {
            line.push(' ');
            line.push_str(&word);
        } else {
            lines.push(std::mem::replace(&mut line, word));
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// `text` if it fits in `width` columns, else `…` plus its rightmost characters.
fn shorten_left(text: &str, width: usize) -> String {
    if measure_text_width(text) <= width {
        return text.to_owned();
    }
    let keep = width.saturating_sub(1);
    let mut tail: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = measure_text_width(c.encode_utf8(&mut [0; 4]));
        if used + w > keep {
            break;
        }
        used += w;
        tail.push(c);
    }
    tail.reverse();
    format!("…{}", tail.into_iter().collect::<String>())
}

fn running_label(step: Step, page: u32, pages: u32) -> String {
    match step {
        Step::Render => format!("rendering page {page}/{pages}"),
        Step::TextLayer => format!("reading text layer of page {page}/{pages}"),
        Step::Layout => "detecting layout".to_owned(),
        Step::Recognize => "recognizing".to_owned(),
        Step::Assemble => "assembling".to_owned(),
    }
}

fn done_label(step: Step, page: u32, pages: u32, regions: Option<u32>, recognized: u32) -> String {
    match step {
        Step::Render => format!("rendered page {page}/{pages}"),
        Step::TextLayer => format!("text layer of page {page}/{pages}"),
        Step::Layout => format!("layout: {}", count(regions.unwrap_or(0), "region")),
        Step::Recognize => format!("recognized {}", count(recognized, "region")),
        Step::Assemble => "assembled".to_owned(),
    }
}

impl<W: Write> Renderer for RichRenderer<W> {
    fn render(&mut self, event: &ProgressEvent) {
        self.now = (self.clock)();
        // FileFinished reads the file view before it is cleared, so commit first.
        let committed = self.committed_for(event);
        self.update_state(event);
        self.redraw(&committed);
    }

    fn tick(&mut self, now: Duration) {
        self.now = now;
        if self.file.is_some() {
            self.redraw(&[]);
        }
    }

    fn finish(&mut self) {
        self.file = None;
        self.redraw(&[]);
    }
}
