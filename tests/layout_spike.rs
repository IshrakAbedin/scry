//! Spike S2: PP-DocLayoutV4 runs natively (oar-ocr-vl / Candle, CPU) and matches the Python
//! reference from tools/reference_layout.py (IoU ≥ 0.95, same class, same reading order).
//!
//! Model test: needs `models/pp-doclayoutv4/`. Run with
//! `SCRY_MODEL_TESTS=1 cargo test --test layout_spike -- --ignored`.

use std::path::PathBuf;

use oar_ocr_vl::layout::LayoutPostprocessOptions;
use oar_ocr_vl::pp_doclayout::PpDocLayoutV4;
use oar_ocr_vl::utils::parse_device;
use serde_json::Value;

const MIN_IOU: f32 = 0.95;
/// Regions this confident must appear on both sides.
const MUST_MATCH_SCORE: f32 = 0.4;
/// ...and may match a counterpart that is at least this confident.
const THRESHOLD: f32 = 0.3;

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

#[derive(Debug, Clone)]
struct Region {
    label: String,
    score: f32,
    bbox: [f32; 4],
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = w * h;
    let area = |r: &[f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    inter / (area(a) + area(b) - inter)
}

/// For each confident region in `from`, the index of its best same-class match in `to`.
fn match_confident(from: &[Region], to: &[Region]) -> Vec<(usize, Option<usize>)> {
    from.iter()
        .enumerate()
        .filter(|(_, r)| r.score >= MUST_MATCH_SCORE)
        .map(|(i, r)| {
            let best = to
                .iter()
                .enumerate()
                .filter(|(_, c)| c.label == r.label && iou(&c.bbox, &r.bbox) >= MIN_IOU)
                .max_by(|a, b| iou(&a.1.bbox, &r.bbox).total_cmp(&iou(&b.1.bbox, &r.bbox)))
                .map(|(j, _)| j);
            (i, best)
        })
        .collect()
}

fn reference_regions() -> Vec<Region> {
    let path = repo_path(&["tests", "fixtures", "layout-page.reference.json"]);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    json["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| Region {
            label: r["label"].as_str().unwrap().to_owned(),
            score: r["score"].as_f64().unwrap() as f32,
            bbox: serde_json::from_value(r["bbox"].clone()).unwrap(),
        })
        .collect()
}

#[test]
#[ignore = "model test: needs models/pp-doclayoutv4 and SCRY_MODEL_TESTS=1"]
fn pp_doclayout_v4_matches_python_reference() {
    if std::env::var("SCRY_MODEL_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set SCRY_MODEL_TESTS=1");
        return;
    }
    let device = parse_device("cpu").unwrap();
    let detector = PpDocLayoutV4::from_dir(models_dir().join("pp-doclayoutv4"), device)
        .expect("PP-DocLayoutV4 loads from safetensors")
        .with_score_threshold(THRESHOLD)
        .with_postprocess_options(LayoutPostprocessOptions::default());
    let image = image::open(repo_path(&["tests", "fixtures", "layout-page.png"]))
        .unwrap()
        .into_rgb8();

    let ours: Vec<Region> = detector
        .detect(&image)
        .expect("layout inference runs")
        .into_iter()
        .map(|d| Region {
            label: detector.config().label(d.class_id).to_owned(),
            score: d.score,
            bbox: d.bbox,
        })
        .collect();
    let reference = reference_regions();
    for (i, r) in ours.iter().enumerate() {
        eprintln!(
            "rust {:>2}: {:<16} {:.4} {:?}",
            i + 1,
            r.label,
            r.score,
            r.bbox
        );
    }

    // Every confident reference region has a native counterpart, and vice versa.
    let ref_to_ours = match_confident(&reference, &ours);
    for (i, m) in &ref_to_ours {
        assert!(
            m.is_some(),
            "reference region {:?} has no match",
            reference[*i]
        );
    }
    for (i, m) in match_confident(&ours, &reference) {
        assert!(
            m.is_some(),
            "native region {:?} has no reference match",
            ours[i]
        );
    }

    // Reading order: matched regions appear in the same relative order.
    let order: Vec<usize> = ref_to_ours.iter().filter_map(|(_, m)| *m).collect();
    assert!(
        order.windows(2).all(|w| w[0] < w[1]),
        "reading order differs: reference order maps to native indices {order:?}"
    );
}
