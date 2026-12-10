//! T5.3: pipeline orchestration with fake detector and recognizer (SPEC §1, §2; D-28).

mod common;

use std::sync::mpsc;

use common::fixture;
use scry::document::{BBox, Content, RegionClass, Source};
use scry::error::Error;
use scry::events::ProgressEvent;
use scry::ingest::discover::{InputFile, InputKind};
use scry::ingest::text_layer::OcrMode;
use scry::layout::{FakeLayoutDetector, RawRegion};
use scry::pipeline::{Pipeline, PipelineOptions};
use scry::recognize::{FakeRecognizer, Task};

fn raw(label: &str, score: f32, bbox: [f32; 4]) -> RawRegion {
    RawRegion {
        label: label.to_owned(),
        score,
        bbox,
    }
}

/// Regions for a 120x80 marker image: title, text, an image, and one below the threshold.
fn marker_layout() -> FakeLayoutDetector {
    FakeLayoutDetector::new(vec![
        raw("doc_title", 0.9, [0.0, 0.0, 30.0, 20.0]),
        raw("text", 0.8, [10.5, 30.2, 100.0, 50.0]),
        raw("image", 0.7, [60.0, 55.0, 110.0, 75.0]),
        raw("text", 0.1, [0.0, 0.0, 5.0, 5.0]),
    ])
}

fn echo_recognizer() -> FakeRecognizer {
    FakeRecognizer::new(|crop, task| format!("{task:?} {}x{}", crop.width(), crop.height()))
}

fn options() -> PipelineOptions {
    PipelineOptions::default()
}

fn image(name: &str) -> InputFile {
    InputFile {
        path: fixture(name),
        kind: InputKind::Image,
    }
}

fn pdf(name: &str) -> InputFile {
    InputFile {
        path: fixture(name),
        kind: InputKind::Pdf,
    }
}

#[test]
fn image_page_goes_through_layout_crop_and_recognition() {
    let (layout, recognizer) = (marker_layout(), echo_recognizer());
    let pipeline = Pipeline::new(&layout, &recognizer, options());
    let (tx, _rx) = mpsc::channel();
    let doc = pipeline.process_file(0, &image("marker.png"), &tx).unwrap();

    assert_eq!(doc.input, fixture("marker.png"));
    assert_eq!(doc.pages.len(), 1);
    let page = &doc.pages[0];
    assert_eq!((page.number, page.width, page.height), (1, 120, 80));
    let summary: Vec<_> = page
        .regions
        .iter()
        .map(|r| (r.id, r.order, r.class, r.source))
        .collect();
    assert_eq!(
        summary,
        [
            (1, 1, RegionClass::DocTitle, Source::Ocr),
            (2, 2, RegionClass::Text, Source::Ocr),
            (3, 3, RegionClass::Image, Source::Ocr),
        ]
    );
    // Crops cover the box outward to whole pixels: [10.5, 30.2, 100, 50] -> 10..100 x 30..50.
    assert_eq!(
        page.regions[0].content,
        Content::Text {
            text: "Text 30x20".into()
        }
    );
    assert_eq!(
        page.regions[1].content,
        Content::Text {
            text: "Text 90x20".into()
        }
    );
    assert_eq!(
        page.regions[1].bbox,
        BBox::new(10.5, f64::from(30.2f32), 100.0, 50.0)
    );
    // Figures are placeholders: never sent to the recognizer.
    assert_eq!(page.regions[2].content, Content::Figure { path: None });
    assert_eq!(
        recognizer.calls(),
        [((30, 20), Task::Text), ((90, 20), Task::Text)]
    );
    assert_eq!(layout.seen_pages(), [(120, 80)]);
}

#[test]
fn tables_formulas_and_charts_get_their_tasks() {
    let layout = FakeLayoutDetector::new(vec![
        raw("table", 0.9, [0.0, 0.0, 50.0, 40.0]),
        raw("display_formula", 0.9, [0.0, 40.0, 50.0, 60.0]),
        raw("chart", 0.9, [50.0, 0.0, 120.0, 80.0]),
    ]);
    let recognizer = FakeRecognizer::new(|_, task| task.prompt().to_owned());
    let pipeline = Pipeline::new(&layout, &recognizer, options());
    let (tx, _rx) = mpsc::channel();
    let doc = pipeline.process_file(0, &image("marker.png"), &tx).unwrap();
    let contents: Vec<_> = doc.pages[0]
        .regions
        .iter()
        .map(|r| r.content.clone())
        .collect();
    assert_eq!(
        contents,
        [
            Content::Table {
                html: "Table Recognition:".into()
            },
            Content::Formula {
                latex: "Formula Recognition:".into()
            },
            Content::Chart {
                text: "Chart Recognition:".into()
            },
        ]
    );
}

#[test]
fn events_describe_the_work_in_order() {
    let (layout, recognizer) = (marker_layout(), echo_recognizer());
    let pipeline = Pipeline::new(&layout, &recognizer, options());
    let (tx, rx) = mpsc::channel();
    pipeline.process_file(3, &image("marker.png"), &tx).unwrap();
    drop(tx);
    let events: Vec<String> = rx
        .iter()
        .map(|e| match e {
            ProgressEvent::FileStarted { file, pages, .. } => format!("file {file} start {pages}p"),
            ProgressEvent::StepStarted { page, step, .. } => format!("p{page} {step:?} start"),
            ProgressEvent::StepFinished { page, step, .. } => format!("p{page} {step:?} done"),
            ProgressEvent::LayoutFound { page, regions, .. } => format!("p{page} layout {regions}"),
            ProgressEvent::RegionRecognized {
                page, done, total, ..
            } => format!("p{page} region {done}/{total}"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        events,
        [
            "file 3 start 1p",
            "p1 Render start",
            "p1 Render done",
            "p1 Layout start",
            "p1 Layout done",
            "p1 layout 3",
            "p1 Recognize start",
            "p1 region 1/2",
            "p1 region 2/2",
            "p1 Recognize done",
            "p1 Assemble start",
            "p1 Assemble done",
        ]
    );
}

#[test]
fn multi_page_tiff_respects_page_selection() {
    let (layout, recognizer) = (FakeLayoutDetector::new(vec![]), echo_recognizer());
    let opts = PipelineOptions {
        pages: Some("2-".parse().unwrap()),
        ..options()
    };
    let pipeline = Pipeline::new(&layout, &recognizer, opts);
    let (tx, _rx) = mpsc::channel();
    let doc = pipeline
        .process_file(0, &image("multipage-3.tiff"), &tx)
        .unwrap();
    assert_eq!(
        doc.pages.iter().map(|p| p.number).collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(layout.seen_pages().len(), 2);
}

#[test]
fn pdf_text_layer_is_used_natively_in_auto_mode() {
    let (layout, recognizer) = (marker_layout(), echo_recognizer());
    let pipeline = Pipeline::new(&layout, &recognizer, options());
    let (tx, _rx) = mpsc::channel();
    let doc = pipeline
        .process_file(0, &pdf("text-3page.pdf"), &tx)
        .unwrap();
    assert_eq!(doc.pages.len(), 3);
    assert!(layout.seen_pages().is_empty(), "no models for native pages");
    for (i, page) in doc.pages.iter().enumerate() {
        let n = i + 1;
        // US Letter at the default 200 dpi.
        assert_eq!(
            (page.number, page.width, page.height),
            (n as u32, 1700, 2200)
        );
        assert_eq!(page.regions.len(), 1);
        let r = &page.regions[0];
        assert_eq!(
            (r.class, r.source, r.score, r.order),
            (RegionClass::Text, Source::Native, 1.0, 1)
        );
        assert_eq!(r.bbox, BBox::new(0.0, 0.0, 1700.0, 2200.0));
        let Content::Text { text } = &r.content else {
            panic!("{:?}", r.content)
        };
        assert_eq!(text.trim(), format!("Page {n} of 3"));
    }
}

#[test]
fn scanned_pdf_and_ocr_always_go_through_the_models() {
    let (layout, recognizer) = (
        FakeLayoutDetector::new(vec![raw("text", 0.9, [0.0, 0.0, 10.0, 10.0])]),
        echo_recognizer(),
    );
    let opts = PipelineOptions {
        dpi: 72,
        ..options()
    };
    let pipeline = Pipeline::new(&layout, &recognizer, opts);
    let (tx, _rx) = mpsc::channel();
    let scan = pipeline
        .process_file(0, &pdf("scanned-1page.pdf"), &tx)
        .unwrap();
    assert_eq!(scan.pages[0].regions[0].source, Source::Ocr);
    assert_eq!(layout.seen_pages(), [(612, 792)]);

    let (layout, recognizer) = (FakeLayoutDetector::new(vec![]), echo_recognizer());
    let opts = PipelineOptions {
        dpi: 72,
        ocr: OcrMode::Always,
        pages: Some("1".parse().unwrap()),
        ..options()
    };
    let pipeline = Pipeline::new(&layout, &recognizer, opts);
    pipeline
        .process_file(0, &pdf("text-3page.pdf"), &tx)
        .unwrap();
    assert_eq!(
        layout.seen_pages(),
        [(612, 792)],
        "--ocr always renders and runs layout"
    );
}

#[test]
fn ocr_never_uses_the_text_layer_even_for_scans() {
    let (layout, recognizer) = (marker_layout(), echo_recognizer());
    let opts = PipelineOptions {
        ocr: OcrMode::Never,
        ..options()
    };
    let pipeline = Pipeline::new(&layout, &recognizer, opts);
    let (tx, _rx) = mpsc::channel();
    let doc = pipeline
        .process_file(0, &pdf("scanned-1page.pdf"), &tx)
        .unwrap();
    assert!(layout.seen_pages().is_empty());
    assert!(
        doc.pages[0].regions.is_empty(),
        "an empty text layer gives an empty page"
    );
}

#[test]
fn backend_failures_and_bad_files_are_errors_for_that_file() {
    let (layout, recognizer) = (FakeLayoutDetector::failing("boom"), echo_recognizer());
    let pipeline = Pipeline::new(&layout, &recognizer, options());
    let (tx, _rx) = mpsc::channel();
    let err = pipeline
        .process_file(0, &image("marker.png"), &tx)
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Inference {
                stage: "layout",
                ..
            }
        ),
        "{err:?}"
    );

    let (layout, recognizer) = (marker_layout(), FakeRecognizer::failing("oom"));
    let pipeline = Pipeline::new(&layout, &recognizer, options());
    let err = pipeline
        .process_file(0, &image("marker.png"), &tx)
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Inference {
                stage: "recognize",
                ..
            }
        ),
        "{err:?}"
    );

    let err = pipeline
        .process_file(0, &image("corrupt.png"), &tx)
        .unwrap_err();
    assert!(matches!(err, Error::Input { .. }), "{err:?}");
    let opts = PipelineOptions {
        pages: Some("5".parse().unwrap()),
        ..options()
    };
    let pipeline = Pipeline::new(&layout, &recognizer, opts);
    let err = pipeline
        .process_file(0, &image("marker.png"), &tx)
        .unwrap_err();
    assert!(err.to_string().contains("selects no pages"), "{err}");
}
