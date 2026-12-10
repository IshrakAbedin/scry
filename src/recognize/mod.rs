//! Region recognition (SPEC §2.3): PaddleOCR-VL behind the `Recognizer` trait, so tests use
//! fakes and a different backend can be added without touching the pipeline.

pub mod oar;

use std::sync::Mutex;

use image::RgbImage;

use crate::document::{Content, RegionClass};
use crate::error::Error;

/// What the recognizer is asked to do with a crop; each task has its own model prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Task {
    Text,
    Table,
    Formula,
    Chart,
}

impl Task {
    /// The PaddleOCR-VL task prompt.
    pub fn prompt(self) -> &'static str {
        match self {
            Task::Text => "OCR:",
            Task::Table => "Table Recognition:",
            Task::Formula => "Formula Recognition:",
            Task::Chart => "Chart Recognition:",
        }
    }
}

/// The task for a region class, or `None` for visual regions that become figure placeholders.
/// Mirrors the official PaddleOCR-VL pipeline (DECISIONS.md D-26).
pub fn task_for(class: RegionClass) -> Option<Task> {
    match class {
        RegionClass::Table => Some(Task::Table),
        RegionClass::Chart => Some(Task::Chart),
        RegionClass::DisplayFormula | RegionClass::InlineFormula => Some(Task::Formula),
        RegionClass::Image
        | RegionClass::HeaderImage
        | RegionClass::FooterImage
        | RegionClass::Seal => None,
        _ => Some(Task::Text),
    }
}

/// Typed content for a region's recognised `output` (ignored for figures).
pub fn content_for(task: Option<Task>, output: String) -> Content {
    match task {
        Some(Task::Text) => Content::Text { text: output },
        Some(Task::Table) => Content::Table { html: output },
        Some(Task::Formula) => Content::Formula { latex: output },
        Some(Task::Chart) => Content::Chart { text: output },
        None => Content::Figure { path: None },
    }
}

/// Recognises the content of one region crop. Output is deterministic (greedy decoding).
pub trait Recognizer: Send + Sync {
    fn recognize(&self, crop: &RgbImage, task: Task) -> Result<String, Error>;

    /// Recognise several crops in one call, returning one output per crop in order. The
    /// default calls `recognize` for each; backends that batch override it (D-41).
    fn recognize_batch(&self, items: &[(RgbImage, Task)]) -> Result<Vec<String>, Error> {
        items
            .iter()
            .map(|(crop, task)| self.recognize(crop, *task))
            .collect()
    }
}

type Answer = Box<dyn Fn(&RgbImage, Task) -> String + Send + Sync>;

/// A recognizer that answers with a function (or a fixed error) and records its calls.
pub struct FakeRecognizer {
    answer: Result<Answer, String>,
    calls: Mutex<Vec<((u32, u32), Task)>>,
    batches: Mutex<Vec<usize>>,
}

impl std::fmt::Debug for FakeRecognizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeRecognizer")
            .field("calls", &self.calls())
            .finish_non_exhaustive()
    }
}

impl FakeRecognizer {
    pub fn new(answer: impl Fn(&RgbImage, Task) -> String + Send + Sync + 'static) -> Self {
        Self {
            answer: Ok(Box::new(answer)),
            calls: Mutex::new(Vec::new()),
            batches: Mutex::new(Vec::new()),
        }
    }

    /// Every call fails with an `Error::Inference` at the recognize stage.
    pub fn failing(message: impl Into<String>) -> Self {
        Self {
            answer: Err(message.into()),
            calls: Mutex::new(Vec::new()),
            batches: Mutex::new(Vec::new()),
        }
    }

    /// The size of every batch, in order (`recognize` counts as a batch of 1).
    pub fn batches(&self) -> Vec<usize> {
        self.batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// `((width, height), task)` of every call, in order.
    pub fn calls(&self) -> Vec<((u32, u32), Task)> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl FakeRecognizer {
    fn record_batch(&self, size: usize) {
        self.batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(size);
    }

    fn answer_one(&self, crop: &RgbImage, task: Task) -> Result<String, Error> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((crop.dimensions(), task));
        match &self.answer {
            Ok(answer) => Ok(answer(crop, task)),
            Err(message) => Err(Error::Inference {
                stage: "recognize",
                message: message.clone(),
            }),
        }
    }
}

impl Recognizer for FakeRecognizer {
    fn recognize(&self, crop: &RgbImage, task: Task) -> Result<String, Error> {
        self.record_batch(1);
        self.answer_one(crop, task)
    }

    fn recognize_batch(&self, items: &[(RgbImage, Task)]) -> Result<Vec<String>, Error> {
        self.record_batch(items.len());
        items
            .iter()
            .map(|(crop, task)| self.answer_one(crop, *task))
            .collect()
    }
}
