//! PaddleOCR-VL-1.8 through `oar-ocr-vl` (Candle), behind `Recognizer` (SPEC §2.3; D-27).

use std::path::Path;
use std::sync::Mutex;

use image::RgbImage;
use oar_ocr_vl::utils::parse_device;
use oar_ocr_vl::{PaddleOcrVl, PaddleOcrVlTask};

use crate::device::Device;
use crate::error::Error;
use crate::models::{Manifest, require};
use crate::recognize::{Recognizer, Task};

/// The model directory inside the models dir (see `models/manifest.toml`).
pub const MODEL_DIR: &str = "paddleocr-vl-1.8";

/// Generation limit per region; the official page parser's default.
pub const DEFAULT_MAX_NEW_TOKENS: usize = 4096;

/// The production recognizer: greedy decoding plus the model's task post-processing
/// (OTSL tables to HTML, formula wrappers stripped).
///
/// The model keeps its KV cache in a `RefCell` (`Send`, not `Sync`), so calls are serialised
/// by a mutex; one instance cannot decode two regions at once anyway. Parallelism comes from
/// batching (M7).
pub struct OarRecognizer {
    model: Mutex<PaddleOcrVl>,
    max_new_tokens: usize,
}

impl std::fmt::Debug for OarRecognizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OarRecognizer")
            .field("max_new_tokens", &self.max_new_tokens)
            .finish_non_exhaustive()
    }
}

impl OarRecognizer {
    /// Load PaddleOCR-VL-1.8 from `models_dir` onto `device`. Missing files are
    /// `Error::ModelMissing` (exit 4); an unusable device is `Error::GpuUnavailable`.
    pub fn load(models_dir: &Path, device: Device) -> Result<Self, Error> {
        let dir = require(models_dir, &Manifest::builtin(), MODEL_DIR)?;
        let candle_device =
            parse_device(&device.backend_name()).map_err(|e| Error::GpuUnavailable {
                reason: format!("{device}: {e}"),
            })?;
        let model = PaddleOcrVl::from_dir(&dir, candle_device).map_err(|e| Error::Inference {
            stage: "recognize",
            message: format!("could not load {}: {e}", dir.display()),
        })?;
        Ok(Self {
            model: Mutex::new(model),
            max_new_tokens: DEFAULT_MAX_NEW_TOKENS,
        })
    }
}

fn backend_task(task: Task) -> PaddleOcrVlTask {
    match task {
        Task::Text => PaddleOcrVlTask::Ocr,
        Task::Table => PaddleOcrVlTask::Table,
        Task::Formula => PaddleOcrVlTask::Formula,
        Task::Chart => PaddleOcrVlTask::Chart,
    }
}

fn inference(e: impl std::fmt::Display) -> Error {
    Error::Inference {
        stage: "recognize",
        message: e.to_string(),
    }
}

impl Recognizer for OarRecognizer {
    fn recognize(&self, crop: &RgbImage, task: Task) -> Result<String, Error> {
        // A poisoned lock means an earlier call panicked mid-generation; the model holds no
        // state between calls that a later call depends on, so carry on.
        let model = self
            .model
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        model
            .generate(
                std::slice::from_ref(crop),
                &[backend_task(task)],
                self.max_new_tokens,
            )
            .map_err(inference)?
            .pop()
            .ok_or_else(|| inference("the model returned no result"))?
            .map_err(inference)
    }

    /// One batched generation: a single prefill over left-padded prompts, then greedy
    /// decoding of all crops together (`PaddleOcrVl::generate`).
    fn recognize_batch(&self, items: &[(RgbImage, Task)]) -> Result<Vec<String>, Error> {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let model = self
            .model
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (crops, tasks): (Vec<RgbImage>, Vec<PaddleOcrVlTask>) = items
            .iter()
            .map(|(crop, task)| (crop.clone(), backend_task(*task)))
            .unzip();
        model
            .generate(&crops, &tasks, self.max_new_tokens)
            .map_err(inference)?
            .into_iter()
            .map(|r| r.map_err(inference))
            .collect()
    }
}
