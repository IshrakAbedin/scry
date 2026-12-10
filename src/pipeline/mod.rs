//! Orchestration (SPEC §1): page → layout → crops → recognition → assembled `Page`, reporting
//! progress as `ProgressEvent`s. The pipeline never prints (AGENTS.md §8).

use std::path::PathBuf;
use std::time::Instant;

use image::RgbImage;
use image::imageops::crop_imm;

use crate::document::{BBox, Content, Document, Page, Region, RegionClass, Source};
use crate::error::Error;
use crate::events::{ProgressEvent, ProgressSink, Step};
use crate::ingest::discover::{InputFile, InputKind};
use crate::ingest::image::load_image_pages;
use crate::ingest::pages::PageRanges;
use crate::ingest::pdf::PdfFile;
use crate::ingest::pdfium;
use crate::ingest::text_layer::{OcrMode, PageSource, choose};
use crate::layout::{DEFAULT_LAYOUT_THRESHOLD, LayoutDetector, to_layout_regions};
use crate::recognize::{Recognizer, Task, content_for, task_for};

/// What the run options say about processing a file.
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineOptions {
    pub layout_threshold: f32,
    pub ocr: OcrMode,
    pub dpi: u32,
    pub pages: Option<PageRanges>,
    /// Crops per recognizer call (D-41). 1 recognises one region at a time.
    pub batch_size: usize,
}

impl Default for PipelineOptions {
    fn default() -> Self {
        Self {
            layout_threshold: DEFAULT_LAYOUT_THRESHOLD,
            ocr: OcrMode::Auto,
            dpi: 200,
            pages: None,
            batch_size: 1,
        }
    }
}

/// Where `--save-figures` puts one input's figure crops: the directory to write into, and
/// the same directory as written in the output (relative to the output directory, `/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureTarget {
    pub dir: PathBuf,
    pub link: String,
}

/// Turns input files into `Document`s with a layout detector and a recognizer.
pub struct Pipeline<'a> {
    layout: &'a dyn LayoutDetector,
    recognizer: &'a dyn Recognizer,
    options: PipelineOptions,
}

impl std::fmt::Debug for Pipeline<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pipeline")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

/// Emits `StepStarted`, runs `work`, and emits `StepFinished` when it succeeds.
fn step<S, T>(
    sink: &S,
    file: usize,
    page: u32,
    step: Step,
    work: impl FnOnce() -> Result<T, Error>,
) -> Result<T, Error>
where
    S: ProgressSink + ?Sized,
{
    sink.emit(ProgressEvent::StepStarted { file, page, step });
    let start = Instant::now();
    let value = work()?;
    sink.emit(ProgressEvent::StepFinished {
        file,
        page,
        step,
        elapsed: start.elapsed(),
    });
    Ok(value)
}

impl<'a> Pipeline<'a> {
    pub fn new(
        layout: &'a dyn LayoutDetector,
        recognizer: &'a dyn Recognizer,
        options: PipelineOptions,
    ) -> Self {
        Self {
            layout,
            recognizer,
            options,
        }
    }

    /// Process one input file (index `file` in the batch) into a `Document`. Any error is
    /// an error for this file only; `run_batch` decides what it means for the run.
    pub fn process_file<S>(
        &self,
        file: usize,
        input: &InputFile,
        sink: &S,
    ) -> Result<Document, Error>
    where
        S: ProgressSink + ?Sized,
    {
        self.process_file_with_figures(file, input, None, sink)
    }

    /// Like `process_file`, and saves each figure region's crop as
    /// `<figures.dir>/p<page>-r<id>.png` (`--save-figures`), linking it from the region.
    pub fn process_file_with_figures<S>(
        &self,
        file: usize,
        input: &InputFile,
        figures: Option<&FigureTarget>,
        sink: &S,
    ) -> Result<Document, Error>
    where
        S: ProgressSink + ?Sized,
    {
        let pages = match input.kind {
            InputKind::Image => self.image_pages(file, input, figures, sink)?,
            InputKind::Pdf => self.pdf_pages(file, input, figures, sink)?,
        };
        Ok(Document {
            input: input.path.clone(),
            pages,
        })
    }

    fn selected(&self, input: &InputFile, count: u32) -> Result<Vec<u32>, Error> {
        match &self.options.pages {
            None => Ok((1..=count).collect()),
            Some(ranges) => ranges.resolve(count).map_err(|e| Error::Input {
                path: input.path.clone(),
                message: e.to_string(),
            }),
        }
    }

    fn image_pages<S>(
        &self,
        file: usize,
        input: &InputFile,
        figures: Option<&FigureTarget>,
        sink: &S,
    ) -> Result<Vec<Page>, Error>
    where
        S: ProgressSink + ?Sized,
    {
        let mut images = load_image_pages(&input.path)?;
        let count = u32::try_from(images.len()).unwrap_or(u32::MAX);
        let numbers = self.selected(input, count)?;
        emit_file_started(sink, file, input, &numbers);
        let mut pages = Vec::with_capacity(numbers.len());
        for number in numbers {
            // Decoding happened above; Render covers taking the page out of the decoded file.
            let index = (number - 1) as usize;
            let image = step(sink, file, number, Step::Render, || {
                Ok(std::mem::take(&mut images[index]))
            })?;
            pages.push(self.ocr_page(file, number, &image, figures, sink)?);
        }
        Ok(pages)
    }

    fn pdf_pages<S>(
        &self,
        file: usize,
        input: &InputFile,
        figures: Option<&FigureTarget>,
        sink: &S,
    ) -> Result<Vec<Page>, Error>
    where
        S: ProgressSink + ?Sized,
    {
        let pdf = PdfFile::open(pdfium::shared()?, &input.path)?;
        let numbers = pdf.selected_pages(self.options.pages.as_ref())?;
        emit_file_started(sink, file, input, &numbers);
        let dpi = self.options.dpi;
        let mut pages = Vec::with_capacity(numbers.len());
        for number in numbers {
            let source = match self.options.ocr {
                OcrMode::Always => PageSource::Ocr,
                mode => step(sink, file, number, Step::TextLayer, || {
                    let stats = pdf.text_layer(number)?;
                    let source = choose(mode, &stats.usability());
                    tracing::debug!(page = number, ?stats, ?source, "text layer checked");
                    Ok(source)
                })?,
            };
            let page = match source {
                PageSource::Ocr => {
                    let image = step(sink, file, number, Step::Render, || pdf.render(number, dpi))?;
                    self.ocr_page(file, number, &image, figures, sink)?
                }
                PageSource::Native => step(sink, file, number, Step::Assemble, || {
                    let (width, height) = pdf.page_size(number, dpi)?;
                    Ok(native_page(number, width, height, pdf.text(number)?))
                })?,
            };
            pages.push(page);
        }
        Ok(pages)
    }

    /// Layout, crop, recognise and assemble one page image.
    fn ocr_page<S>(
        &self,
        file: usize,
        number: u32,
        image: &RgbImage,
        figures: Option<&FigureTarget>,
        sink: &S,
    ) -> Result<Page, Error>
    where
        S: ProgressSink + ?Sized,
    {
        let size = image.dimensions();
        let regions = step(sink, file, number, Step::Layout, || {
            let raw = self.layout.detect(image)?;
            to_layout_regions(&raw, size, self.options.layout_threshold)
        })?;
        sink.emit(ProgressEvent::LayoutFound {
            file,
            page: number,
            regions: u32::try_from(regions.len()).unwrap_or(u32::MAX),
        });

        let total = u32::try_from(
            regions
                .iter()
                .filter(|r| task_for(r.class).is_some())
                .count(),
        )
        .unwrap_or(u32::MAX);
        let contents = step(sink, file, number, Step::Recognize, || {
            // Recognise in reading order, `batch_size` crops per call; regions without a
            // task (figures) get no model call.
            let jobs: Vec<(usize, Task)> = regions
                .iter()
                .enumerate()
                .filter_map(|(i, r)| task_for(r.class).map(|task| (i, task)))
                .collect();
            let mut outputs: Vec<String> = vec![String::new(); regions.len()];
            let mut done = 0;
            for chunk in jobs.chunks(self.options.batch_size.max(1)) {
                let items: Vec<(RgbImage, Task)> = chunk
                    .iter()
                    .map(|&(i, task)| (crop(image, &regions[i].bbox), task))
                    .collect();
                let texts = self.recognizer.recognize_batch(&items)?;
                tracing::debug!(page = number, crops = items.len(), "recognized a batch");
                if texts.len() != items.len() {
                    return Err(Error::Inference {
                        stage: "recognize",
                        message: format!(
                            "expected {} outputs from the recognizer, got {}",
                            items.len(),
                            texts.len()
                        ),
                    });
                }
                for (&(i, _), text) in chunk.iter().zip(texts) {
                    outputs[i] = text;
                    done += 1;
                    sink.emit(ProgressEvent::RegionRecognized {
                        file,
                        page: number,
                        done,
                        total,
                    });
                }
            }
            let mut contents = Vec::with_capacity(regions.len());
            for (region, output) in regions.iter().zip(outputs) {
                let mut content = content_for(task_for(region.class), output);
                if let (Content::Figure { path }, Some(target)) = (&mut content, figures) {
                    *path = Some(save_figure(
                        image,
                        &region.bbox,
                        target,
                        number,
                        region.order,
                    )?);
                }
                contents.push(content);
            }
            Ok(contents)
        })?;

        step(sink, file, number, Step::Assemble, || {
            Ok(Page {
                number,
                width: size.0,
                height: size.1,
                regions: regions
                    .into_iter()
                    .zip(contents)
                    .map(|(r, content)| Region {
                        id: r.order,
                        class: r.class,
                        bbox: r.bbox,
                        polygon: None,
                        score: r.score,
                        order: r.order,
                        source: Source::Ocr,
                        content,
                    })
                    .collect(),
            })
        })
    }
}

fn emit_file_started<S>(sink: &S, file: usize, input: &InputFile, numbers: &[u32])
where
    S: ProgressSink + ?Sized,
{
    sink.emit(ProgressEvent::FileStarted {
        file,
        path: input.path.clone(),
        pages: u32::try_from(numbers.len()).unwrap_or(u32::MAX),
    });
}

/// A page taken from the PDF text layer: one text region covering the page (D-28).
fn native_page(number: u32, width: u32, height: u32, text: String) -> Page {
    let regions = if text.trim().is_empty() {
        Vec::new()
    } else {
        vec![Region {
            id: 1,
            class: RegionClass::Text,
            bbox: BBox::new(0.0, 0.0, f64::from(width), f64::from(height)),
            polygon: None,
            score: 1.0,
            order: 1,
            source: Source::Native,
            content: Content::Text { text },
        }]
    };
    Page {
        number,
        width,
        height,
        regions,
    }
}

/// Save a figure crop as `<target.dir>/p<page>-r<id>.png`; returns its link path.
fn save_figure(
    image: &RgbImage,
    bbox: &BBox,
    target: &FigureTarget,
    page: u32,
    id: u32,
) -> Result<PathBuf, Error> {
    let name = format!("p{page}-r{id}.png");
    let path = target.dir.join(&name);
    let output_error = |message: String| Error::Output {
        path: path.clone(),
        message,
    };
    std::fs::create_dir_all(&target.dir).map_err(|e| output_error(e.to_string()))?;
    crop(image, bbox)
        .save_with_format(&path, image::ImageFormat::Png)
        .map_err(|e| output_error(e.to_string()))?;
    Ok(PathBuf::from(format!("{}/{name}", target.link)))
}

/// The crop for a box: whole pixels covering it, at least 1x1, inside the image.
fn crop(image: &RgbImage, bbox: &BBox) -> RgbImage {
    let (w, h) = image.dimensions();
    // Boxes are already clipped to the page (`to_layout_regions`), so these are in range.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let px = |v: f64, max: u32| (v.max(0.0) as u32).min(max);
    let x1 = px(bbox.x1().floor(), w.saturating_sub(1));
    let y1 = px(bbox.y1().floor(), h.saturating_sub(1));
    let x2 = px(bbox.x2().ceil(), w).max(x1 + 1);
    let y2 = px(bbox.y2().ceil(), h).max(y1 + 1);
    crop_imm(image, x1, y1, x2 - x1, y2 - y1).to_image()
}
