//! T2.1: domain types serialise to the documented JSON shape and round-trip losslessly.

use std::path::PathBuf;

use scry::document::{BBox, Content, Document, Page, Polygon, Region, RegionClass, Source};
use serde_json::json;

fn sample_document() -> Document {
    let title = Region {
        id: 1,
        class: RegionClass::DocTitle,
        bbox: BBox::new(76.5, 73.9, 674.2, 110.7),
        polygon: None,
        score: 0.83,
        order: 1,
        source: Source::Ocr,
        content: Content::Text {
            text: "Quarterly Report".into(),
        },
    };
    let table = Region {
        id: 2,
        class: RegionClass::Table,
        bbox: BBox::new(78.0, 525.5, 761.6, 709.7),
        polygon: Some(Polygon {
            points: vec![[78.0, 525.5], [761.6, 525.5], [761.6, 709.7], [78.0, 709.7]],
        }),
        score: 0.99,
        order: 2,
        source: Source::Ocr,
        content: Content::Table {
            html: "<table><tr><td>Q1</td></tr></table>".into(),
        },
    };
    let formula = Region {
        id: 3,
        class: RegionClass::DisplayFormula,
        bbox: BBox::new(10.0, 20.0, 30.0, 40.0),
        polygon: None,
        score: 0.9,
        order: 3,
        source: Source::Ocr,
        content: Content::Formula {
            latex: r"E = mc^2".into(),
        },
    };
    let figure = Region {
        id: 4,
        class: RegionClass::Image,
        bbox: BBox::new(0.0, 0.0, 100.0, 50.0),
        polygon: None,
        score: 0.7,
        order: 4,
        source: Source::Ocr,
        content: Content::Figure {
            path: Some(PathBuf::from("figures").join("page1-4.png")),
        },
    };
    let native = Region {
        id: 1,
        class: RegionClass::Text,
        bbox: BBox::new(0.0, 0.0, 612.0, 792.0),
        polygon: None,
        score: 1.0,
        order: 1,
        source: Source::Native,
        content: Content::Text {
            text: "Hello scry 12345 – ünïcode".into(),
        },
    };
    Document {
        input: PathBuf::from("dir with space").join("résumé.pdf"),
        pages: vec![
            Page {
                number: 1,
                width: 850,
                height: 1100,
                regions: vec![title, table, formula, figure],
            },
            Page {
                number: 2,
                width: 612,
                height: 792,
                regions: vec![native],
            },
        ],
    }
}

#[test]
fn document_round_trips_through_json() {
    let doc = sample_document();
    let text = serde_json::to_string_pretty(&doc).unwrap();
    let back: Document = serde_json::from_str(&text).unwrap();
    assert_eq!(back, doc);
}

#[test]
fn region_serialises_to_documented_shape() {
    let doc = sample_document();
    let value = serde_json::to_value(&doc.pages[0].regions[0]).unwrap();
    assert_eq!(
        value,
        json!({
            "id": 1,
            "class": "doc_title",
            "bbox": [76.5, 73.9, 674.2, 110.7],
            "score": 0.83,
            "order": 1,
            "source": "ocr",
            "content": {"kind": "text", "text": "Quarterly Report"}
        }),
        "polygon is omitted when absent; class and source are snake_case"
    );
    let table = serde_json::to_value(&doc.pages[0].regions[1]).unwrap();
    assert_eq!(
        table["polygon"],
        json!([[78.0, 525.5], [761.6, 525.5], [761.6, 709.7], [78.0, 709.7]])
    );
    assert_eq!(
        table["content"],
        json!({"kind": "table", "html": "<table><tr><td>Q1</td></tr></table>"})
    );
}

#[test]
fn figure_without_saved_crop_has_no_path() {
    let value = serde_json::to_value(Content::Figure { path: None }).unwrap();
    assert_eq!(value, json!({"kind": "figure"}));
}

/// All 25 PP-DocLayoutV4 labels (models/pp-doclayoutv4/config.json, id2label).
const V4_LABELS: [&str; 25] = [
    "abstract",
    "algorithm",
    "aside_text",
    "chart",
    "content",
    "display_formula",
    "doc_title",
    "figure_title",
    "footer",
    "footer_image",
    "footnote",
    "formula_number",
    "header",
    "header_image",
    "image",
    "inline_formula",
    "number",
    "paragraph_title",
    "reference",
    "reference_content",
    "seal",
    "table",
    "text",
    "vertical_text",
    "vision_footnote",
];

#[test]
fn every_layout_label_maps_to_a_class_and_back() {
    for label in V4_LABELS {
        let class =
            RegionClass::from_label(label).unwrap_or_else(|| panic!("no RegionClass for {label}"));
        assert_eq!(class.label(), label);
        assert_eq!(serde_json::to_value(class).unwrap(), json!(label));
    }
    assert_eq!(RegionClass::from_label("not_a_label"), None);
    assert_eq!(RegionClass::ALL.len(), V4_LABELS.len());
}

#[test]
fn bbox_reports_size_and_rejects_inverted_corners() {
    let b = BBox::new(10.0, 20.0, 40.0, 60.0);
    assert_eq!((b.width(), b.height()), (30.0, 40.0));
    let err = serde_json::from_value::<BBox>(json!([40.0, 20.0, 10.0, 60.0])).unwrap_err();
    assert!(err.to_string().contains("x2 < x1"), "got: {err}");
}
