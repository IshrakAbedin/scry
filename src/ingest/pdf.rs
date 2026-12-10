//! PDF inputs (SPEC §2.1): page count, page rendering at a DPI, and per-page text layers.
//!
//! Pages are rendered on demand, one at a time: rendering a whole document up front would
//! hold every page image in memory (a US Letter page at 200 dpi is about 11 MB of RGB).

use std::path::{Path, PathBuf};

use image::RgbImage;
use pdfium_render::prelude::{
    PdfDocument, PdfPage, PdfPageObjectCommon, PdfPageObjectType, PdfPageObjectsCommon,
    PdfRenderConfig, Pdfium,
};

use crate::error::Error;
use crate::ingest::pages::PageRanges;
use crate::ingest::text_layer::TextLayerStats;

/// An open PDF document.
pub struct PdfFile<'a> {
    path: PathBuf,
    document: PdfDocument<'a>,
    page_count: u32,
}

impl std::fmt::Debug for PdfFile<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfFile")
            .field("path", &self.path)
            .field("page_count", &self.page_count)
            .finish()
    }
}

impl<'a> PdfFile<'a> {
    /// Open a PDF. A missing, empty or damaged file is an `Error::Input` for that file.
    pub fn open(pdfium: &'a Pdfium, path: &Path) -> Result<Self, Error> {
        if !path.is_file() {
            return Err(input(path, "the file does not exist"));
        }
        if path.metadata().is_ok_and(|m| m.len() == 0) {
            return Err(input(path, "the file is empty"));
        }
        let document = pdfium
            .load_pdf_from_file(path, None)
            .map_err(|e| input(path, format!("could not open the PDF: {e}")))?;
        // PDFium counts pages with a non-negative i32.
        let page_count = u32::try_from(document.pages().len()).unwrap_or(0);
        Ok(Self {
            path: path.to_path_buf(),
            document,
            page_count,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn page_count(&self) -> u32 {
        self.page_count
    }

    /// The 1-based pages to process: all, or those `ranges` selects within this document.
    pub fn selected_pages(&self, ranges: Option<&PageRanges>) -> Result<Vec<u32>, Error> {
        match ranges {
            None => Ok((1..=self.page_count).collect()),
            Some(ranges) => ranges
                .resolve(self.page_count)
                .map_err(|e| input(&self.path, e.to_string())),
        }
    }

    /// Render the 1-based page `number` at `dpi` to RGB.
    pub fn render(&self, number: u32, dpi: u32) -> Result<RgbImage, Error> {
        let page = self.page(number)?;
        let config = PdfRenderConfig::new().scale_page_by_factor(dpi as f32 / 72.0);
        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| self.page_error(number, e))?;
        let image = bitmap.as_image().map_err(|e| self.page_error(number, e))?;
        Ok(image.into_rgb8())
    }

    /// The pixel size page `number` would have if rendered at `dpi`, without rendering it.
    pub fn page_size(&self, number: u32, dpi: u32) -> Result<(u32, u32), Error> {
        let page = self.page(number)?;
        let scale = dpi as f32 / 72.0;
        // Page sizes are small positive point values; the product fits u32 easily.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = |points: f32| (points * scale).round().max(1.0) as u32;
        Ok((px(page.width().value), px(page.height().value)))
    }

    /// The text layer of the 1-based page `number` (empty for scanned pages).
    pub fn text(&self, number: u32) -> Result<String, Error> {
        let page = self.page(number)?;
        let text = page.text().map_err(|e| self.page_error(number, e))?;
        Ok(text.all())
    }

    /// Measure the text layer of the 1-based page `number` (see `ingest::text_layer`).
    pub fn text_layer(&self, number: u32) -> Result<TextLayerStats, Error> {
        let page = self.page(number)?;
        let text = page.text().map_err(|e| self.page_error(number, e))?.all();
        let (width, height) = (page.width().value, page.height().value);
        let page_area = f64::from(width) * f64::from(height);
        let mut coverage: f64 = 0.0;
        if page_area > 0.0 {
            for object in page.objects().iter() {
                if object.object_type() != PdfPageObjectType::Image {
                    continue;
                }
                let Ok(bounds) = object.bounds() else {
                    continue;
                };
                let r = bounds.to_rect();
                // Clip to the page box (origin bottom-left, y up).
                let w = r.right().value.min(width) - r.left().value.max(0.0);
                let h = r.top().value.min(height) - r.bottom().value.max(0.0);
                if w > 0.0 && h > 0.0 {
                    coverage = coverage.max(f64::from(w) * f64::from(h) / page_area);
                }
            }
        }
        Ok(TextLayerStats::new(&text, coverage))
    }

    fn page(&self, number: u32) -> Result<PdfPage<'_>, Error> {
        if number == 0 || number > self.page_count {
            return Err(input(
                &self.path,
                format!(
                    "page {number} does not exist (the document has {} pages)",
                    self.page_count
                ),
            ));
        }
        let index = i32::try_from(number - 1).map_err(|e| self.page_error(number, e))?;
        self.document
            .pages()
            .get(index)
            .map_err(|e| self.page_error(number, e))
    }

    fn page_error(&self, number: u32, e: impl std::fmt::Display) -> Error {
        input(&self.path, format!("page {number}: {e}"))
    }
}

fn input(path: &Path, message: impl Into<String>) -> Error {
    Error::Input {
        path: path.to_path_buf(),
        message: message.into(),
    }
}
