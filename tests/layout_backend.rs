//! T4.4: the `oar-ocr-vl` PP-DocLayoutV4 backend behind `LayoutDetector` (SPEC §2.2; D-24, D-25).
//!
//! Model tests need `models/pp-doclayoutv4/` and run with
//! `SCRY_MODEL_TESTS=1 cargo test --release --test layout_backend -- --ignored`.
//! They replace the S2 spike test: the parity check now goes through the production
//! detector and `to_layout_regions`.

use std::path::PathBuf;

use scry::device::Device;
use scry::error::{Error, ExitStatus};
use scry::layout::oar::{OarLayoutDetector, PostProcessing};
use scry::layout::{DEFAULT_LAYOUT_THRESHOLD, LayoutDetector, LayoutRegion, to_layout_regions};
use serde_json::Value;

const MIN_IOU: f64 = 0.95;
/// Regions this confident must appear on both sides (see D-10 for why there is a margin).
const MUST_MATCH_SCORE: f64 = 0.4;

fn repo_path(parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from(env!("CARGO_MANIFEST_DIR")), |p, s| p.join(s))
}

fn models_dir() -> PathBuf {
    std::env::var_os("SCRY_MODELS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_path(&["models"]))
}

fn model_tests_enabled() -> bool {
    let on = std::env::var("SCRY_MODEL_TESTS").as_deref() == Ok("1");
    if !on {
        eprintln!("skipped: set SCRY_MODEL_TESTS=1");
    }
    on
}

#[test]
fn missing_model_files_are_exit_4_with_a_hint() {
    let empty = tempfile::tempdir().unwrap();
    let err = OarLayoutDetector::load(
        empty.path(),
        Device::Cpu,
        DEFAULT_LAYOUT_THRESHOLD,
        PostProcessing::PaddleX,
    )
    .expect_err("loading from an empty directory fails");
    assert!(
        matches!(&err, Error::ModelMissing { model, .. } if model == "pp-doclayoutv4"),
        "{err:?}"
    );
    assert_eq!(err.exit_status(), ExitStatus::MissingResources);
    assert!(err.hint().unwrap().contains("scry models where"));
}

#[test]
fn default_threshold_is_the_backend_default() {
    assert_eq!(
        DEFAULT_LAYOUT_THRESHOLD,
        oar_ocr_vl::pp_doclayout::PpDocLayoutV4::DEFAULT_SCORE_THRESHOLD
    );
}

#[derive(Debug)]
struct Reference {
    label: String,
    score: f64,
    bbox: [f64; 4],
}

fn reference_regions() -> Vec<Reference> {
    let path = repo_path(&["tests", "fixtures", "layout-page.reference.json"]);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    json["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| Reference {
            label: r["label"].as_str().unwrap().to_owned(),
            score: r["score"].as_f64().unwrap(),
            bbox: serde_json::from_value(r["bbox"].clone()).unwrap(),
        })
        .collect()
}

fn iou(a: [f64; 4], b: [f64; 4]) -> f64 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = w * h;
    let area = |r: [f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    inter / (area(a) + area(b) - inter)
}

fn corners(r: &LayoutRegion) -> [f64; 4] {
    [r.bbox.x1(), r.bbox.y1(), r.bbox.x2(), r.bbox.y2()]
}

fn detect(post: PostProcessing) -> Vec<LayoutRegion> {
    let detector =
        OarLayoutDetector::load(&models_dir(), Device::Cpu, DEFAULT_LAYOUT_THRESHOLD, post)
            .expect("PP-DocLayoutV4 loads");
    let detector: &dyn LayoutDetector = &detector;
    let page = image::open(repo_path(&["tests", "fixtures", "layout-page.png"]))
        .unwrap()
        .into_rgb8();
    let raw = detector.detect(&page).expect("layout inference runs");
    to_layout_regions(&raw, page.dimensions(), DEFAULT_LAYOUT_THRESHOLD).unwrap()
}

#[test]
#[ignore = "model test: needs models/pp-doclayoutv4 and SCRY_MODEL_TESTS=1"]
fn raw_output_matches_the_python_reference() {
    if !model_tests_enabled() {
        return;
    }
    let ours = detect(PostProcessing::Raw);
    let reference = reference_regions();
    for r in &ours {
        eprintln!(
            "rust {:>2}: {:<16} {:.4} {:?}",
            r.order,
            r.class.label(),
            r.score,
            corners(r)
        );
    }
    let best =
        |label: &str, bbox: [f64; 4], pool: &mut dyn Iterator<Item = (usize, &str, [f64; 4])>| {
            pool.filter(|(_, l, b)| *l == label && iou(*b, bbox) >= MIN_IOU)
                .max_by(|a, b| iou(a.2, bbox).total_cmp(&iou(b.2, bbox)))
                .map(|(i, _, _)| i)
        };
    // Every confident reference region has a same-class native match, in the same order.
    let mut matched = Vec::new();
    for r in reference.iter().filter(|r| r.score >= MUST_MATCH_SCORE) {
        let mut pool = ours
            .iter()
            .enumerate()
            .map(|(i, o)| (i, o.class.label(), corners(o)));
        let m = best(&r.label, r.bbox, &mut pool);
        assert!(m.is_some(), "reference region {r:?} has no native match");
        matched.extend(m);
    }
    assert!(
        matched.windows(2).all(|w| w[0] < w[1]),
        "reading order differs: {matched:?}"
    );
    // ...and every confident native region has a reference match.
    for o in ours.iter().filter(|o| o.score >= MUST_MATCH_SCORE) {
        let mut pool = reference
            .iter()
            .enumerate()
            .map(|(i, r)| (i, r.label.as_str(), r.bbox));
        assert!(
            best(o.class.label(), corners(o), &mut pool).is_some(),
            "native region {o:?} has no reference match"
        );
    }
}

#[test]
#[ignore = "model test: needs models/pp-doclayoutv4 and SCRY_MODEL_TESTS=1"]
fn paddlex_post_processing_removes_duplicates_and_keeps_content() {
    if !model_tests_enabled() {
        return;
    }
    let raw = detect(PostProcessing::Raw);
    let filtered = detect(PostProcessing::PaddleX);
    for r in &filtered {
        eprintln!(
            "paddlex {:>2}: {:<16} {:.4} {:?}",
            r.order,
            r.class.label(),
            r.score,
            corners(r)
        );
    }
    // Nothing is invented: every filtered region is a raw region (PaddleX snaps boxes to
    // whole pixels, so corners may move by less than 1 px).
    let same_box = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0);
    for f in &filtered {
        assert!(
            raw.iter()
                .any(|r| r.class == f.class && same_box(corners(r), corners(f))),
            "{f:?} not in raw output"
        );
    }
    // No two filtered regions describe the same area.
    for (i, a) in filtered.iter().enumerate() {
        for b in &filtered[i + 1..] {
            assert!(
                iou(corners(a), corners(b)) < 0.8,
                "duplicates survived: {a:?} / {b:?}"
            );
        }
    }
    // Every confident raw region is still covered by a filtered region.
    for r in raw.iter().filter(|r| r.score >= MUST_MATCH_SCORE) {
        assert!(
            filtered.iter().any(|f| iou(corners(r), corners(f)) >= 0.8),
            "{r:?} lost by filtering"
        );
    }
}
