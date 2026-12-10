//! The JSON writer (SPEC §2.4; DECISIONS.md D-30). The schema is documented in
//! `docs/output-schema.md`; change `SCHEMA_VERSION` with any incompatible change.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::device::Device;
use crate::document::{Document, Page};
use crate::models::Manifest;

/// Version of the JSON output schema.
pub const SCHEMA_VERSION: u32 = 1;

/// A model used for the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelInfo {
    pub name: String,
    pub repo: String,
    pub revision: String,
}

/// Facts about the run that produced a document.
#[derive(Debug, Clone, PartialEq)]
pub struct RunMetadata {
    pub scry_version: String,
    pub models: Vec<ModelInfo>,
    pub layout_device: Device,
    pub recognize_device: Device,
    /// Time spent on this input.
    pub elapsed: Duration,
}

impl RunMetadata {
    /// The pinned models of a manifest, in manifest order.
    pub fn models_from(manifest: &Manifest) -> Vec<ModelInfo> {
        manifest
            .models
            .iter()
            .map(|m| ModelInfo {
                name: m.dir.clone(),
                repo: m.repo.clone(),
                revision: m.revision.clone(),
            })
            .collect()
    }
}

#[derive(Serialize)]
struct Output<'a> {
    schema_version: u32,
    input: String,
    run: Run<'a>,
    pages: &'a [Page],
}

#[derive(Serialize)]
struct Run<'a> {
    scry_version: &'a str,
    models: &'a [ModelInfo],
    devices: Devices,
    elapsed_ms: u64,
}

#[derive(Serialize)]
struct Devices {
    layout: String,
    recognize: String,
}

/// A path as text with `/` separators on every platform.
pub fn portable_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Render a document as pretty-printed JSON ending with one `\n`.
pub fn render(document: &Document, run: &RunMetadata) -> String {
    let output = Output {
        schema_version: SCHEMA_VERSION,
        input: portable_path(&document.input),
        run: Run {
            scry_version: &run.scry_version,
            models: &run.models,
            devices: Devices {
                layout: run.layout_device.backend_name(),
                recognize: run.recognize_device.backend_name(),
            },
            elapsed_ms: u64::try_from(run.elapsed.as_millis()).unwrap_or(u64::MAX),
        },
        pages: &document.pages,
    };
    // Invariant: these types only hold strings, numbers and string-keyed structs, which
    // serde_json always serialises.
    #[allow(clippy::expect_used)]
    let mut text = serde_json::to_string_pretty(&output).expect("document serialises");
    text.push('\n');
    text
}
