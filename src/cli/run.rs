//! Running `scry <inputs>` (SPEC §2.4, §4; DECISIONS.md D-32): device choice, input discovery,
//! lazily loaded models, the pipeline, writers, and where output goes.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use image::RgbImage;

use crate::cli::{FormatArg, RunArgs};
use crate::device::{Device, probe_system, requested_device, select};
use crate::document::Document;
use crate::error::{Error, ExitStatus};
use crate::events::{FileOutcome, ProgressEvent, ProgressSink};
use crate::ingest::discover::{discover, run_batch};
use crate::layout::oar::{OarLayoutDetector, PostProcessing};
use crate::layout::{DEFAULT_LAYOUT_THRESHOLD, LayoutDetector, RawRegion};
use crate::models::Manifest;
use crate::output::json::RunMetadata;
use crate::output::{Format, OutputNames, json, markdown, text};
use crate::pipeline::{Pipeline, PipelineOptions};
use crate::recognize::oar::OarRecognizer;
use crate::recognize::{Recognizer, Task};

impl From<FormatArg> for Format {
    fn from(arg: FormatArg) -> Self {
        match arg {
            FormatArg::Md => Format::Markdown,
            FormatArg::Json => Format::Json,
            FormatArg::Txt => Format::Text,
        }
    }
}

/// A model loaded on first use, so runs that never need it (native-text PDFs) skip the load.
#[derive(Debug)]
struct Lazy<T> {
    cell: OnceLock<T>,
    load: fn(&Path, Device, f32) -> Result<T, Error>,
    models_dir: PathBuf,
    device: Device,
    threshold: f32,
}

impl<T> Lazy<T> {
    fn new(
        load: fn(&Path, Device, f32) -> Result<T, Error>,
        models_dir: &Path,
        device: Device,
        threshold: f32,
    ) -> Self {
        Self {
            cell: OnceLock::new(),
            load,
            models_dir: models_dir.to_path_buf(),
            device,
            threshold,
        }
    }

    /// The model, loading it on the first call. A failed load is retried on the next call;
    /// it fails the same way, and `run_batch` stops at the first exit-4/5 error anyway.
    fn get(&self) -> Result<&T, Error> {
        if let Some(model) = self.cell.get() {
            return Ok(model);
        }
        let start = std::time::Instant::now();
        let model = (self.load)(&self.models_dir, self.device, self.threshold)?;
        tracing::info!(
            model = std::any::type_name::<T>().rsplit("::").next().unwrap_or("model"),
            device = %self.device,
            elapsed = ?start.elapsed(),
            "model loaded"
        );
        Ok(self.cell.get_or_init(|| model))
    }
}

fn load_layout(dir: &Path, device: Device, threshold: f32) -> Result<OarLayoutDetector, Error> {
    OarLayoutDetector::load(dir, device, threshold, PostProcessing::PaddleX)
}

fn load_recognizer(dir: &Path, device: Device, _threshold: f32) -> Result<OarRecognizer, Error> {
    OarRecognizer::load(dir, device)
}

impl LayoutDetector for Lazy<OarLayoutDetector> {
    fn detect(&self, page: &RgbImage) -> Result<Vec<RawRegion>, Error> {
        self.get()?.detect(page)
    }
}

impl Recognizer for Lazy<OarRecognizer> {
    fn recognize(&self, crop: &RgbImage, task: Task) -> Result<String, Error> {
        self.get()?.recognize(crop, task)
    }

    fn recognize_batch(&self, items: &[(RgbImage, Task)]) -> Result<Vec<String>, Error> {
        self.get()?.recognize_batch(items)
    }
}

/// Crops per recognizer call on `device` (D-41). The CPU gains nothing from batching
/// (measured in T7.3); the GPU value is unmeasured until T7.4.
pub fn recognition_batch_size(device: Device) -> usize {
    match device {
        Device::Cpu => 1,
        Device::Cuda { .. } | Device::Metal => 4,
    }
}

/// Process every input. `Err` is a run-level failure before any file was processed (usage,
/// GPU unavailable, output directory); per-file failures are reported through `sink` and
/// reflected in the returned status.
pub fn run<S>(
    args: &RunArgs,
    models_dir: &Path,
    stdout: &mut dyn Write,
    sink: &S,
) -> Result<ExitStatus, Error>
where
    S: ProgressSink + ?Sized,
{
    let device_env = std::env::var("SCRY_DEVICE").ok();
    let requested = requested_device(args.device, device_env.as_deref())?;
    let probes = probe_system();
    tracing::debug!(?requested, ?probes, "device probe");
    let plan = select(requested, &probes)?;
    tracing::info!(
        layout = %plan.layout,
        recognize = %plan.recognize,
        reason = plan.cpu_reason.as_deref().unwrap_or("-"),
        "device selected"
    );

    let entries = discover(&args.inputs, args.recursive);
    tracing::info!(inputs = entries.len(), "inputs discovered");
    if args.output.is_none() && entries.len() > 1 {
        return Err(Error::Usage(format!(
            "the inputs expand to {} files; add --output <DIR> to write one file per input",
            entries.len()
        )));
    }
    if let Some(dir) = &args.output {
        fs::create_dir_all(dir).map_err(|e| Error::Output {
            path: dir.clone(),
            message: e.to_string(),
        })?;
    }

    sink.emit(ProgressEvent::RunStarted {
        inputs: entries.len(),
        layout_device: plan.layout,
        recognize_device: plan.recognize,
    });
    if let Some(reason) = &plan.cpu_reason {
        sink.emit(ProgressEvent::Note {
            message: reason.clone(),
        });
    }

    let threshold = args.layout_threshold.unwrap_or(DEFAULT_LAYOUT_THRESHOLD);
    let layout = Lazy::new(load_layout, models_dir, plan.layout, threshold);
    let recognizer = Lazy::new(load_recognizer, models_dir, plan.recognize, threshold);
    let pipeline = Pipeline::new(
        &layout,
        &recognizer,
        PipelineOptions {
            layout_threshold: threshold,
            ocr: args.ocr.into(),
            dpi: args.dpi,
            pages: args.pages.clone(),
            batch_size: recognition_batch_size(plan.recognize),
        },
    );

    let format = Format::from(args.format);
    let mut names = args
        .output
        .as_deref()
        .map(|dir| OutputNames::new(dir, format));
    let metadata = |elapsed| RunMetadata {
        scry_version: env!("CARGO_PKG_VERSION").to_owned(),
        models: RunMetadata::models_from(&Manifest::builtin()),
        layout_device: plan.layout,
        recognize_device: plan.recognize,
        elapsed,
    };

    Ok(run_batch(entries, sink, |index, file| {
        let start = Instant::now();
        let planned = names.as_mut().map(|n| n.plan(&file.path));
        let figures = planned
            .as_ref()
            .filter(|_| args.save_figures)
            .map(|p| &p.figures);
        let document = pipeline.process_file_with_figures(index, file, figures, sink)?;
        let rendered = render(format, &document, &metadata(start.elapsed()));
        let output = match planned {
            Some(planned) => {
                fs::write(&planned.document, rendered).map_err(|e| Error::Output {
                    path: planned.document.clone(),
                    message: e.to_string(),
                })?;
                Some(planned.document)
            }
            None => {
                stdout
                    .write_all(rendered.as_bytes())
                    .and_then(|()| stdout.flush())
                    .map_err(|e| Error::Output {
                        path: PathBuf::from("<stdout>"),
                        message: e.to_string(),
                    })?;
                None
            }
        };
        Ok(FileOutcome::Done {
            output,
            pages: u32::try_from(document.pages.len()).unwrap_or(u32::MAX),
            regions: u32::try_from(
                document
                    .pages
                    .iter()
                    .map(|p| p.regions.len())
                    .sum::<usize>(),
            )
            .unwrap_or(u32::MAX),
        })
    }))
}

fn render(format: Format, document: &Document, metadata: &RunMetadata) -> String {
    match format {
        Format::Markdown => markdown::render(document),
        Format::Json => json::render(document, metadata),
        Format::Text => text::render(document),
    }
}
