//! The plain renderer (SPEC §5; DECISIONS.md D-35): one line per finished piece of work, no
//! ANSI codes. Also quiet mode (`-q`): failures only.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use crate::events::{FileOutcome, ProgressEvent, Step};
use crate::ui::Renderer;
pub use crate::ui::format::format_duration;
use crate::ui::format::{count, show_path};

#[derive(Debug, Default)]
struct PageState {
    elapsed: Duration,
    recognized: u32,
    ocr: bool,
}

/// Writes plain lines to `out` (stderr in the app). Write errors are ignored: progress is
/// not worth failing a run for.
#[derive(Debug)]
pub struct PlainRenderer<W: Write> {
    out: W,
    quiet: bool,
    version: String,
    inputs: usize,
    files: HashMap<usize, (PathBuf, u32)>,
    pages: HashMap<(usize, u32), PageState>,
}

impl<W: Write> PlainRenderer<W> {
    pub fn new(out: W, quiet: bool, version: &str) -> Self {
        Self {
            out,
            quiet,
            version: version.to_owned(),
            inputs: 0,
            files: HashMap::new(),
            pages: HashMap::new(),
        }
    }

    fn line(&mut self, text: &str) {
        let _ = writeln!(self.out, "{text}");
    }

    fn tag(&self, file: usize) -> String {
        format!("[{}/{}]", file + 1, self.inputs.max(file + 1))
    }

    fn page_tag(&self, file: usize, page: u32) -> String {
        let pages = self.files.get(&file).map_or(0, |(_, pages)| *pages);
        format!("{} page {page}/{pages}", self.tag(file))
    }
}

impl<W: Write> Renderer for PlainRenderer<W> {
    fn render(&mut self, event: &ProgressEvent) {
        if self.quiet {
            if let ProgressEvent::FileFinished {
                outcome: FileOutcome::Failed { message, hint },
                ..
            } = event
            {
                self.line(&format!("scry: {message}"));
                if let Some(hint) = hint {
                    self.line(&format!("  {hint}"));
                }
            }
            return;
        }
        match event {
            ProgressEvent::RunStarted {
                inputs,
                layout_device,
                recognize_device,
            } => {
                self.inputs = *inputs;
                let devices = if layout_device == recognize_device {
                    format!("on {layout_device}")
                } else {
                    format!("layout on {layout_device}, recognition on {recognize_device}")
                };
                let text = format!(
                    "scry {}: {} {devices}",
                    self.version,
                    count(*inputs as u64, "input")
                );
                self.line(&text);
            }
            ProgressEvent::Note { message } => self.line(&format!("note: {message}")),
            ProgressEvent::FileStarted { file, path, pages } => {
                self.files.insert(*file, (path.clone(), *pages));
                let text = format!(
                    "{} {} ({})",
                    self.tag(*file),
                    show_path(path),
                    count(*pages, "page")
                );
                self.line(&text);
            }
            ProgressEvent::StepStarted { .. } => {}
            ProgressEvent::StepFinished {
                file,
                page,
                step,
                elapsed,
            } => {
                let state = self.pages.entry((*file, *page)).or_default();
                state.elapsed += *elapsed;
                if *step == Step::Layout {
                    state.ocr = true;
                }
                let (recognized, ocr, total) = (state.recognized, state.ocr, state.elapsed);
                match step {
                    Step::Recognize if recognized > 0 => {
                        let text = format!(
                            "{}: recognized {} in {}",
                            self.page_tag(*file, *page),
                            count(recognized, "region"),
                            format_duration(*elapsed)
                        );
                        self.line(&text);
                    }
                    Step::Assemble => {
                        let how = if ocr { "ocr" } else { "text layer" };
                        let text = format!(
                            "{} done in {} ({how})",
                            self.page_tag(*file, *page),
                            format_duration(total)
                        );
                        self.line(&text);
                    }
                    _ => {}
                }
            }
            ProgressEvent::LayoutFound {
                file,
                page,
                regions,
            } => {
                let text = format!(
                    "{}: {} found",
                    self.page_tag(*file, *page),
                    count(*regions, "region")
                );
                self.line(&text);
            }
            ProgressEvent::RegionRecognized {
                file, page, done, ..
            } => {
                self.pages.entry((*file, *page)).or_default().recognized = *done;
            }
            ProgressEvent::FileFinished {
                file,
                outcome,
                elapsed,
            } => match outcome {
                FileOutcome::Done {
                    output,
                    pages,
                    regions,
                } => {
                    let target = output.as_deref().map_or("stdout".to_owned(), show_path);
                    let text = format!(
                        "{} done: {}, {} -> {target} ({})",
                        self.tag(*file),
                        count(*pages, "page"),
                        count(*regions, "region"),
                        format_duration(*elapsed)
                    );
                    self.line(&text);
                }
                FileOutcome::Failed { message, hint } => {
                    let text = format!("{} failed: {message}", self.tag(*file));
                    self.line(&text);
                    if let Some(hint) = hint {
                        self.line(&format!("      {hint}"));
                    }
                }
            },
            ProgressEvent::RunFinished {
                succeeded,
                failed,
                elapsed,
            } => {
                let text = if *failed == 0 {
                    format!(
                        "finished: {} in {}",
                        count(*succeeded as u64, "file"),
                        format_duration(*elapsed)
                    )
                } else {
                    format!(
                        "finished: {succeeded} of {} succeeded, {failed} failed ({})",
                        count((succeeded + failed) as u64, "file"),
                        format_duration(*elapsed)
                    )
                };
                self.line(&text);
            }
        }
    }

    fn finish(&mut self) {
        let _ = self.out.flush();
    }
}
