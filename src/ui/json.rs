//! The JSON-lines renderer (SPEC §5; DECISIONS.md D-36): one JSON object per event on its own
//! line, for scripts. Documented in `docs/output-schema.md` ("Progress events").

use std::io::Write;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::events::{FileOutcome, ProgressEvent, Step};
use crate::ui::Renderer;
use crate::ui::format::show_path;

/// Version of the progress-event schema (the `v` key of every line).
pub const EVENTS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug)]
pub struct JsonRenderer<W: Write> {
    out: W,
}

impl<W: Write> JsonRenderer<W> {
    pub fn new(out: W) -> Self {
        Self { out }
    }
}

fn ms(d: &Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

fn step_name(step: Step) -> &'static str {
    match step {
        Step::Render => "render",
        Step::TextLayer => "text_layer",
        Step::Layout => "layout",
        Step::Recognize => "recognize",
        Step::Assemble => "assemble",
    }
}

/// The JSON object for one event.
pub fn event_json(event: &ProgressEvent) -> Value {
    let (name, fields) = match event {
        ProgressEvent::RunStarted {
            inputs,
            layout_device,
            recognize_device,
        } => (
            "run_started",
            json!({
                "inputs": inputs,
                "devices": {
                    "layout": layout_device.backend_name(),
                    "recognize": recognize_device.backend_name(),
                },
            }),
        ),
        ProgressEvent::Note { message } => ("note", json!({ "message": message })),
        ProgressEvent::FileStarted { file, path, pages } => (
            "file_started",
            json!({ "file": file, "path": show_path(path), "pages": pages }),
        ),
        ProgressEvent::StepStarted { file, page, step } => (
            "step_started",
            json!({ "file": file, "page": page, "step": step_name(*step) }),
        ),
        ProgressEvent::StepFinished {
            file,
            page,
            step,
            elapsed,
        } => (
            "step_finished",
            json!({ "file": file, "page": page, "step": step_name(*step), "elapsed_ms": ms(elapsed) }),
        ),
        ProgressEvent::LayoutFound {
            file,
            page,
            regions,
        } => (
            "layout_found",
            json!({ "file": file, "page": page, "regions": regions }),
        ),
        ProgressEvent::RegionRecognized {
            file,
            page,
            done,
            total,
        } => (
            "region_recognized",
            json!({ "file": file, "page": page, "done": done, "total": total }),
        ),
        ProgressEvent::FileFinished {
            file,
            outcome,
            elapsed,
        } => (
            "file_finished",
            match outcome {
                FileOutcome::Done {
                    output,
                    pages,
                    regions,
                } => json!({
                    "file": file,
                    "status": "done",
                    "output": output.as_deref().map(show_path),
                    "pages": pages,
                    "regions": regions,
                    "elapsed_ms": ms(elapsed),
                }),
                FileOutcome::Failed { message, hint } => json!({
                    "file": file,
                    "status": "failed",
                    "message": message,
                    "hint": hint,
                    "elapsed_ms": ms(elapsed),
                }),
            },
        ),
        ProgressEvent::RunFinished {
            succeeded,
            failed,
            elapsed,
        } => (
            "run_finished",
            json!({ "succeeded": succeeded, "failed": failed, "elapsed_ms": ms(elapsed) }),
        ),
    };
    let mut object = Map::new();
    object.insert("v".into(), json!(EVENTS_SCHEMA_VERSION));
    object.insert("event".into(), json!(name));
    if let Value::Object(fields) = fields {
        object.extend(fields);
    }
    Value::Object(object)
}

impl<W: Write> Renderer for JsonRenderer<W> {
    fn render(&mut self, event: &ProgressEvent) {
        let _ = writeln!(self.out, "{}", event_json(event));
    }

    fn finish(&mut self) {
        let _ = self.out.flush();
    }
}

/// A run-level error (before or instead of the batch) as a JSON line, so stderr stays
/// line-by-line JSON in `--progress json` mode.
pub fn run_error_json(error: &crate::error::Error) -> Value {
    json!({
        "v": EVENTS_SCHEMA_VERSION,
        "event": "error",
        "message": error.to_string(),
        "hint": error.hint(),
        "exit_code": error.exit_status().code(),
    })
}
