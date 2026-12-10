//! PP-DocLayoutV4 through `oar-ocr-vl` (Candle), behind `LayoutDetector` (SPEC §2.2; D-25).

use std::path::Path;

use image::RgbImage;
use oar_ocr_vl::layout::LayoutPostprocessOptions;
use oar_ocr_vl::pp_doclayout::PpDocLayoutV4;
use oar_ocr_vl::utils::parse_device;

use crate::device::Device;
use crate::error::Error;
use crate::layout::{LayoutDetector, RawRegion};
use crate::models::{Manifest, require};

/// The model directory inside the models dir (see `models/manifest.toml`).
pub const MODEL_DIR: &str = "pp-doclayoutv4";

/// Which filtering runs on the detector output (D-24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PostProcessing {
    /// PaddleX-equivalent NMS and containment filtering, as in the official pipeline.
    #[default]
    PaddleX,
    /// Raw detector output; used for parity with the transformers reference.
    Raw,
}

/// The production layout detector.
pub struct OarLayoutDetector {
    model: PpDocLayoutV4,
}

impl std::fmt::Debug for OarLayoutDetector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OarLayoutDetector").finish_non_exhaustive()
    }
}

impl OarLayoutDetector {
    /// Load PP-DocLayoutV4 from `models_dir` onto `device`. Missing or incomplete model files
    /// are `Error::ModelMissing` (exit 4); a device this build cannot use is
    /// `Error::GpuUnavailable`.
    pub fn load(
        models_dir: &Path,
        device: Device,
        threshold: f32,
        post: PostProcessing,
    ) -> Result<Self, Error> {
        let dir = require(models_dir, &Manifest::builtin(), MODEL_DIR)?;
        let candle_device =
            parse_device(&device_name(device)).map_err(|e| Error::GpuUnavailable {
                reason: format!("{device}: {e}"),
            })?;
        let options = match post {
            PostProcessing::PaddleX => LayoutPostprocessOptions::paddlex(),
            PostProcessing::Raw => LayoutPostprocessOptions::default(),
        };
        let model = PpDocLayoutV4::from_dir(&dir, candle_device)
            .map_err(|e| Error::Inference {
                stage: "layout",
                message: format!("could not load {}: {e}", dir.display()),
            })?
            .with_score_threshold(threshold)
            .with_postprocess_options(options);
        Ok(Self { model })
    }
}

/// The `oar-ocr-vl` device string for a selected `Device`.
pub fn device_name(device: Device) -> String {
    match device {
        Device::Cpu => "cpu".to_owned(),
        Device::Cuda { ordinal } => format!("cuda:{ordinal}"),
        Device::Metal => "metal".to_owned(),
    }
}

impl LayoutDetector for OarLayoutDetector {
    fn detect(&self, page: &RgbImage) -> Result<Vec<RawRegion>, Error> {
        let detections = self.model.detect(page).map_err(|e| Error::Inference {
            stage: "layout",
            message: e.to_string(),
        })?;
        let config = self.model.config();
        Ok(detections
            .into_iter()
            .map(|d| RawRegion {
                label: config.label(d.class_id).to_owned(),
                score: d.score,
                bbox: d.bbox,
            })
            .collect())
    }
}
