//! T5.6 (part 1): plain-text writer, output names, and saving figure crops (SPEC §2.4; D-31).

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use common::fixture;
use scry::document::{BBox, Content, Document, Page, Region, RegionClass, Source};
use scry::ingest::discover::{InputFile, InputKind};
use scry::layout::{FakeLayoutDetector, RawRegion};
use scry::output::text::render;
use scry::output::{Format, OutputNames};
use scry::pipeline::{FigureTarget, Pipeline, PipelineOptions};
use scry::recognize::FakeRecognizer;

fn region(order: u32, class: RegionClass, content: Content) -> Region {
    Region {
        id: order,
        class,
        bbox: BBox::new(0.0, 0.0, 1.0, 1.0),
        polygon: None,
        score: 0.9,
        order,
        source: Source::Ocr,
        content,
    }
}

fn text(s: &str) -> Content {
    Content::Text { text: s.to_owned() }
}

#[test]
fn text_snapshot() {
    let page1 = Page {
        number: 1,
        width: 100,
        height: 100,
        regions: vec![
            region(1, RegionClass::Header, text("Running header")),
            region(2, RegionClass::DocTitle, text("Annual Report")),
            region(3, RegionClass::Text, text("Revenue grew.\r\nCosts fell.  ")),
            region(4, RegionClass::DisplayFormula, Content::Formula { latex: "E = mc^2".into() }),
            region(5, RegionClass::Table, Content::Table { html: "<table><tr><td>Q</td><td>N</td></tr><tr><td>Q1</td><td>a<br>b</td></tr></table>".into() }),
            region(6, RegionClass::Table, Content::Table { html: "<table><tr><td colspan=2>merged</td></tr><tr><td>x</td><td>y</td></tr></table>".into() }),
            region(7, RegionClass::Image, Content::Figure { path: None }),
            region(8, RegionClass::Chart, Content::Chart { text: "Year | Value".into() }),
            region(9, RegionClass::Number, text("1")),
        ],
    };
    let page2 = Page {
        number: 2,
        width: 100,
        height: 100,
        regions: vec![region(1, RegionClass::Text, text("Second page."))],
    };
    let doc = Document {
        input: PathBuf::from("r.pdf"),
        pages: vec![page1, page2],
    };
    insta::assert_snapshot!("text_document", render(&doc));
}

#[test]
fn empty_document_is_empty_text() {
    assert_eq!(
        render(&Document {
            input: PathBuf::from("a"),
            pages: vec![]
        }),
        ""
    );
}

#[test]
fn formats_have_extensions() {
    assert_eq!(Format::Markdown.extension(), "md");
    assert_eq!(Format::Json.extension(), "json");
    assert_eq!(Format::Text.extension(), "txt");
}

#[test]
fn output_names_use_the_stem_and_never_collide() {
    let out = Path::new("out");
    let mut names = OutputNames::new(out, Format::Markdown);
    let a = names.plan(Path::new("a").join("report.pdf").as_path());
    let b = names.plan(Path::new("b").join("report.png").as_path());
    let c = names.plan(Path::new("rapport été.tiff"));
    let d = names.plan(Path::new("report-2.pdf"));
    assert_eq!(a.document, out.join("report.md"));
    assert_eq!(b.document, out.join("report-2.md"));
    assert_eq!(c.document, out.join("rapport été.md"));
    assert_eq!(
        d.document,
        out.join("report-2-2.md"),
        "an explicit report-2 does not clash either"
    );
    assert_eq!(
        a.figures,
        FigureTarget {
            dir: out.join("report_figures"),
            link: "report_figures".into()
        }
    );
    assert_eq!(b.figures.link, "report-2_figures");
}

#[test]
fn output_names_are_case_insensitive_where_files_are() {
    let mut names = OutputNames::new(Path::new("o"), Format::Json);
    names.plan(Path::new("Report.pdf"));
    let second = names.plan(Path::new("report.pdf"));
    assert_eq!(second.document, Path::new("o").join("report-2.json"));
}

#[test]
fn pipeline_saves_figure_crops_and_links_them() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = FakeLayoutDetector::new(vec![
        RawRegion {
            label: "image".into(),
            score: 0.9,
            bbox: [0.0, 0.0, 30.0, 20.0],
        },
        RawRegion {
            label: "text".into(),
            score: 0.9,
            bbox: [40.0, 30.0, 100.0, 50.0],
        },
        RawRegion {
            label: "seal".into(),
            score: 0.9,
            bbox: [60.0, 40.0, 110.0, 75.0],
        },
    ]);
    let recognizer = FakeRecognizer::new(|_, _| "t".into());
    let pipeline = Pipeline::new(&layout, &recognizer, PipelineOptions::default());
    let target = FigureTarget {
        dir: tmp.path().join("marker_figures"),
        link: "marker_figures".into(),
    };
    let input = InputFile {
        path: fixture("marker.png"),
        kind: InputKind::Image,
    };
    let (tx, _rx) = mpsc::channel();
    let doc = pipeline
        .process_file_with_figures(0, &input, Some(&target), &tx)
        .unwrap();

    let regions = &doc.pages[0].regions;
    assert_eq!(
        regions[0].content,
        Content::Figure {
            path: Some(PathBuf::from("marker_figures/p1-r1.png"))
        }
    );
    assert_eq!(
        regions[2].content,
        Content::Figure {
            path: Some(PathBuf::from("marker_figures/p1-r3.png"))
        }
    );
    let saved = image::open(tmp.path().join("marker_figures").join("p1-r1.png"))
        .unwrap()
        .into_rgb8();
    assert_eq!(saved.dimensions(), (30, 20));
    let [r, g, b] = saved.get_pixel(5, 5).0;
    assert!(
        r > 200 && g < 60 && b < 60,
        "the crop is the red marker block"
    );
    assert!(
        tmp.path()
            .join("marker_figures")
            .join("p1-r3.png")
            .is_file()
    );
}

#[test]
fn no_figures_means_no_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = FakeLayoutDetector::new(vec![RawRegion {
        label: "text".into(),
        score: 0.9,
        bbox: [0.0, 0.0, 30.0, 20.0],
    }]);
    let recognizer = FakeRecognizer::new(|_, _| "t".into());
    let pipeline = Pipeline::new(&layout, &recognizer, PipelineOptions::default());
    let target = FigureTarget {
        dir: tmp.path().join("x_figures"),
        link: "x_figures".into(),
    };
    let input = InputFile {
        path: fixture("marker.png"),
        kind: InputKind::Image,
    };
    let (tx, _rx) = mpsc::channel();
    pipeline
        .process_file_with_figures(0, &input, Some(&target), &tx)
        .unwrap();
    assert!(!target.dir.exists());
}
