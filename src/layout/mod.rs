//! Layout detection (SPEC §2.2): PP-DocLayoutV4 behind the `LayoutDetector` trait, so tests
//! use fakes and backends can be swapped.

pub mod oar;

use std::sync::Mutex;

use image::RgbImage;

use crate::document::{BBox, RegionClass};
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

/// Default `--layout-threshold`: the score threshold of the reference PP-DocLayoutV4 config
/// (also `oar-ocr-vl`'s default; checked in the gated backend test).
pub const DEFAULT_LAYOUT_THRESHOLD: f32 = 0.3;

/// A detected region in domain terms, before recognition.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutRegion {
    /// 1-based reading-order position within the page.
    pub order: u32,
    pub class: RegionClass,
    /// In page-image pixels, inside the page and never empty.
    pub bbox: BBox,
    pub score: f64,
}

/// Map backend output (in reading order) to domain regions on a `page` of
/// `(width, height)` pixels (DECISIONS.md D-24):
/// - drop scores below `threshold` (inclusive bound) and non-finite scores or coordinates;
/// - normalise corners, clip to the page, and drop boxes left with no area;
/// - map labels to `RegionClass`; an unknown label means the model files do not match this
///   build, which is an `Error::Inference` rather than silently lost content;
/// - number the survivors 1, 2, 3... keeping the model's reading order.
pub fn to_layout_regions(
    raw: &[RawRegion],
    page: (u32, u32),
    threshold: f32,
) -> Result<Vec<LayoutRegion>, Error> {
    let (page_w, page_h) = (f64::from(page.0), f64::from(page.1));
    let mut regions = Vec::with_capacity(raw.len());
    for detection in raw {
        let class = RegionClass::from_label(&detection.label).ok_or_else(|| Error::Inference {
            stage: "layout",
            message: format!(
                "the layout model returned an unknown label `{}`; the model files may not \
                 match this version of scry (run `scry models verify`)",
                detection.label
            ),
        })?;
        if !detection.score.is_finite() || detection.score < threshold {
            continue;
        }
        let [xa, ya, xb, yb] = detection.bbox.map(f64::from);
        if ![xa, ya, xb, yb].iter().all(|v| v.is_finite()) {
            continue;
        }
        let x1 = xa.min(xb).clamp(0.0, page_w);
        let x2 = xa.max(xb).clamp(0.0, page_w);
        let y1 = ya.min(yb).clamp(0.0, page_h);
        let y2 = ya.max(yb).clamp(0.0, page_h);
        if x2 <= x1 || y2 <= y1 {
            continue;
        }
        let order = u32::try_from(regions.len() + 1).unwrap_or(u32::MAX);
        regions.push(LayoutRegion {
            order,
            class,
            bbox: BBox::new(x1, y1, x2, y2),
            score: f64::from(detection.score),
        });
    }
    Ok(regions)
}
