//! Layout detection (SPEC §2.2): PP-DocLayoutV4 behind the `LayoutDetector` trait, so tests
//! use fakes and backends can be swapped.

use std::sync::Mutex;

use image::RgbImage;

use crate::error::Error;

/// One detection as a backend reports it: the model's own label, its confidence, and the box
/// `[x1, y1, x2, y2]` in pixels of the image passed to `detect`.
#[derive(Debug, Clone, PartialEq)]
pub struct RawRegion {
    pub label: String,
    pub score: f32,
    pub bbox: [f32; 4],
}

/// Finds layout regions on a page image. Results are in the model's reading order.
pub trait LayoutDetector: Send + Sync {
    fn detect(&self, page: &RgbImage) -> Result<Vec<RawRegion>, Error>;
}

/// A detector that returns fixed regions (or a fixed error) and records the page sizes it
/// was given. For tests of everything downstream of layout.
#[derive(Debug)]
pub struct FakeLayoutDetector {
    result: Result<Vec<RawRegion>, String>,
    seen: Mutex<Vec<(u32, u32)>>,
}

impl FakeLayoutDetector {
    pub fn new(regions: Vec<RawRegion>) -> Self {
        Self {
            result: Ok(regions),
            seen: Mutex::new(Vec::new()),
        }
    }

    /// Every call fails with an `Error::Inference` at the layout stage.
    pub fn failing(message: impl Into<String>) -> Self {
        Self {
            result: Err(message.into()),
            seen: Mutex::new(Vec::new()),
        }
    }

    /// `(width, height)` of every page passed to `detect`, in call order.
    pub fn seen_pages(&self) -> Vec<(u32, u32)> {
        self.seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl LayoutDetector for FakeLayoutDetector {
    fn detect(&self, page: &RgbImage) -> Result<Vec<RawRegion>, Error> {
        self.seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(page.dimensions());
        self.result.clone().map_err(|message| Error::Inference {
            stage: "layout",
            message,
        })
    }
}
