//! Domain types: a parsed document, its pages and their layout regions.
//!
//! These types are the library's output and serialise to the JSON format (SPEC §2.4,
//! `docs/output-schema.md` from T5.5). Coordinates are pixels of the page image the layout
//! model saw, with the origin at the top-left. They are `f64` so that values round-trip
//! through JSON exactly.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// One input file after parsing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    /// The input path as given by the user.
    pub input: PathBuf,
    pub pages: Vec<Page>,
}

/// One page (or one image) of a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// 1-based page number within the input.
    pub number: u32,
    /// Width of the page image in pixels.
    pub width: u32,
    /// Height of the page image in pixels.
    pub height: u32,
    /// Regions in reading order.
    pub regions: Vec<Region>,
}

/// A layout region and its recognised content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    /// Identifier, unique within the page.
    pub id: u32,
    pub class: RegionClass,
    pub bbox: BBox,
    /// The detector's quadrilateral (or finer polygon), when it provides one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polygon: Option<Polygon>,
    /// Detector confidence in `0..=1` (1 for native text).
    pub score: f64,
    /// 1-based reading-order position within the page.
    pub order: u32,
    pub source: Source,
    pub content: Content,
}

/// Where a region's content came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Layout detection plus the recognition model.
    Ocr,
    /// The PDF's own text layer.
    Native,
}

/// The recognised content of a region, by kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Text {
        text: String,
    },
    Table {
        html: String,
    },
    Formula {
        latex: String,
    },
    Chart {
        text: String,
    },
    /// Not recognised (images, figures); optionally saved as a crop (`--save-figures`).
    Figure {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<PathBuf>,
    },
}

/// Axis-aligned box `[x1, y1, x2, y2]`, with `x1 <= x2` and `y1 <= y2`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "[f64; 4]", into = "[f64; 4]")]
pub struct BBox {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl BBox {
    /// A box from two corners, in any order.
    pub fn new(xa: f64, ya: f64, xb: f64, yb: f64) -> Self {
        Self {
            x1: xa.min(xb),
            y1: ya.min(yb),
            x2: xa.max(xb),
            y2: ya.max(yb),
        }
    }

    pub fn x1(&self) -> f64 {
        self.x1
    }
    pub fn y1(&self) -> f64 {
        self.y1
    }
    pub fn x2(&self) -> f64 {
        self.x2
    }
    pub fn y2(&self) -> f64 {
        self.y2
    }
    pub fn width(&self) -> f64 {
        self.x2 - self.x1
    }
    pub fn height(&self) -> f64 {
        self.y2 - self.y1
    }
}

impl TryFrom<[f64; 4]> for BBox {
    type Error = String;

    /// Strict: serialised boxes must already be ordered.
    fn try_from([x1, y1, x2, y2]: [f64; 4]) -> Result<Self, Self::Error> {
        if x2 < x1 {
            return Err(format!("invalid bbox: x2 < x1 ({x2} < {x1})"));
        }
        if y2 < y1 {
            return Err(format!("invalid bbox: y2 < y1 ({y2} < {y1})"));
        }
        Ok(Self { x1, y1, x2, y2 })
    }
}

impl From<BBox> for [f64; 4] {
    fn from(b: BBox) -> Self {
        [b.x1, b.y1, b.x2, b.y2]
    }
}

/// A polygon as a list of `[x, y]` points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Polygon {
    pub points: Vec<[f64; 2]>,
}

macro_rules! region_classes {
    ($($variant:ident => $label:literal),+ $(,)?) => {
        /// Layout region class: the PP-DocLayoutV4 label set.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum RegionClass {
            $(#[serde(rename = $label)] $variant,)+
        }

        impl RegionClass {
            /// Every class, in label order.
            pub const ALL: &'static [RegionClass] = &[$(RegionClass::$variant,)+];

            /// The model's label string, e.g. `"doc_title"`.
            pub fn label(self) -> &'static str {
                match self {
                    $(RegionClass::$variant => $label,)+
                }
            }

            /// The class for a model label string.
            pub fn from_label(label: &str) -> Option<Self> {
                match label {
                    $($label => Some(RegionClass::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

region_classes! {
    Abstract => "abstract",
    Algorithm => "algorithm",
    AsideText => "aside_text",
    Chart => "chart",
    Content => "content",
    DisplayFormula => "display_formula",
    DocTitle => "doc_title",
    FigureTitle => "figure_title",
    Footer => "footer",
    FooterImage => "footer_image",
    Footnote => "footnote",
    FormulaNumber => "formula_number",
    Header => "header",
    HeaderImage => "header_image",
    Image => "image",
    InlineFormula => "inline_formula",
    Number => "number",
    ParagraphTitle => "paragraph_title",
    Reference => "reference",
    ReferenceContent => "reference_content",
    Seal => "seal",
    Table => "table",
    Text => "text",
    VerticalText => "vertical_text",
    VisionFootnote => "vision_footnote",
}
