//! Progress events: how the core library reports what it is doing (AGENTS.md §8).
//!
//! The core never prints. It emits `ProgressEvent`s into a `ProgressSink`, and the CLI's
//! renderers (`crate::ui`) turn them into terminal output. Durations are measured by the
//! core and carried in the events, so renderers stay deterministic and testable.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use crate::device::Device;

/// A pipeline step within one page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Rendering a PDF page or decoding an image.
    Render,
    /// Reading a PDF text layer.
    TextLayer,
    /// Layout detection.
    Layout,
    /// Region recognition.
    Recognize,
    /// Assembling regions into the page.
    Assemble,
}

/// How one input file ended.
#[derive(Debug, Clone, PartialEq)]
pub enum FileOutcome {
    Done {
        /// Output file, or `None` when written to stdout.
        output: Option<PathBuf>,
        pages: u32,
        regions: u32,
    },
    Failed {
        message: String,
        hint: Option<String>,
    },
}

/// Something that happened during a run. `file` is the 0-based input index; `page` is the
/// 1-based page number.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressEvent {
    RunStarted {
        inputs: usize,
        layout_device: Device,
        recognize_device: Device,
    },
    /// A one-time informational note (for example, why the CPU is used).
    Note {
        message: String,
    },
    FileStarted {
        file: usize,
        path: PathBuf,
        pages: u32,
    },
    StepStarted {
        file: usize,
        page: u32,
        step: Step,
    },
    StepFinished {
        file: usize,
        page: u32,
        step: Step,
        elapsed: Duration,
    },
    LayoutFound {
        file: usize,
        page: u32,
        regions: u32,
    },
    RegionRecognized {
        file: usize,
        page: u32,
        done: u32,
        total: u32,
    },
    FileFinished {
        file: usize,
        outcome: FileOutcome,
        elapsed: Duration,
    },
    RunFinished {
        succeeded: usize,
        failed: usize,
        elapsed: Duration,
    },
}

/// Where the core sends its progress events.
pub trait ProgressSink {
    fn emit(&self, event: ProgressEvent);
}

impl ProgressSink for mpsc::Sender<ProgressEvent> {
    /// A closed receiver means nobody is rendering; progress is not worth failing for.
    fn emit(&self, event: ProgressEvent) {
        let _ = self.send(event);
    }
}
