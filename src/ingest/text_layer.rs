//! Is a PDF page's native text layer usable, and should the page be OCR'd (SPEC §2.1, D-22)?
//!
//! Pure logic, no PDFium: `ingest::pdf` measures a page into `TextLayerStats`.

/// At least this many non-whitespace characters make a text layer worth using.
pub const MIN_TEXT_CHARS: usize = 8;
/// More than this share of garbage characters (U+FFFD, private use) makes it unusable.
pub const MAX_GARBAGE_RATIO: f64 = 0.1;
/// One image covering at least this share of the page area makes it a scan.
pub const PAGE_COVERING_IMAGE: f64 = 0.9;

/// Measurements of one page's text layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextLayerStats {
    /// Non-whitespace characters in the extracted text.
    pub chars: usize,
    /// Of those, replacement or private-use characters (failed font decoding).
    pub garbage: usize,
    /// Largest share of the page area covered by a single image, 0.0 to 1.0.
    pub image_coverage: f64,
}

/// Verdict on a text layer, with the reason when it is not usable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Usability {
    Usable,
    TooLittleText { chars: usize },
    Garbled { ratio: f64 },
    PageCoveringImage { coverage: f64 },
}

/// The `--ocr` option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OcrMode {
    /// OCR only pages without a usable text layer.
    #[default]
    Auto,
    /// OCR every page.
    Always,
    /// Never OCR: use the text layer as it is, even if empty.
    Never,
}

/// Where a page's content comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSource {
    Native,
    Ocr,
}

impl TextLayerStats {
    pub fn new(text: &str, image_coverage: f64) -> Self {
        let mut chars = 0;
        let mut garbage = 0;
        for c in text.chars().filter(|c| !c.is_whitespace()) {
            chars += 1;
            if is_garbage(c) {
                garbage += 1;
            }
        }
        Self {
            chars,
            garbage,
            image_coverage: image_coverage.clamp(0.0, 1.0),
        }
    }

    pub fn usability(&self) -> Usability {
        if self.image_coverage >= PAGE_COVERING_IMAGE {
            return Usability::PageCoveringImage {
                coverage: self.image_coverage,
            };
        }
        if self.chars < MIN_TEXT_CHARS {
            return Usability::TooLittleText { chars: self.chars };
        }
        // chars >= MIN_TEXT_CHARS > 0 here, and counts stay far below 2^52.
        #[allow(clippy::cast_precision_loss)]
        let ratio = self.garbage as f64 / self.chars as f64;
        if ratio > MAX_GARBAGE_RATIO {
            return Usability::Garbled { ratio };
        }
        Usability::Usable
    }
}

fn is_garbage(c: char) -> bool {
    c == '\u{FFFD}'
        || ('\u{E000}'..='\u{F8FF}').contains(&c)
        || ('\u{F0000}'..='\u{10FFFF}').contains(&c)
}

/// Decide, for one page, whether to use its text layer or run the models.
pub fn choose(mode: OcrMode, usability: &Usability) -> PageSource {
    match (mode, usability) {
        (OcrMode::Always, _) => PageSource::Ocr,
        (OcrMode::Never, _) | (OcrMode::Auto, Usability::Usable) => PageSource::Native,
        (OcrMode::Auto, _) => PageSource::Ocr,
    }
}
