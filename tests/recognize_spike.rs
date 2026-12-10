//! Spike S3: PaddleOCR-VL-1.8 runs natively (oar-ocr-vl / Candle, CPU) and matches the Python
//! reference from tools/reference_recognize.py on a text crop and a table crop.
//! Pass criterion (SPEC §6): normalised edit distance ≤ 0.02 on the decoded text. Token-level
//! equality is reported too.
//!
//! Model test: needs `models/paddleocr-vl-1.8/`. Run with
//! `SCRY_MODEL_TESTS=1 cargo test --release --test recognize_spike -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::Instant;

use oar_ocr_vl::utils::parse_device;
use oar_ocr_vl::{PaddleOcrVl, PaddleOcrVlTask};
use serde_json::Value;

const MAX_EDIT_DISTANCE: f64 = 0.02;
const MAX_NEW_TOKENS: usize = 512;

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

/// Levenshtein distance over Unicode scalar values, divided by the longer length.
fn normalised_edit_distance(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()] as f64 / a.len().max(b.len()) as f64
}

#[test]
fn edit_distance_helper_is_correct() {
    assert_eq!(normalised_edit_distance("", ""), 0.0);
    assert_eq!(normalised_edit_distance("abcd", "abcd"), 0.0);
    assert_eq!(normalised_edit_distance("abcd", "abxd"), 0.25);
    assert_eq!(normalised_edit_distance("kitten", "sitting"), 3.0 / 7.0);
}

#[test]
#[ignore = "model test: needs models/paddleocr-vl-1.8 and SCRY_MODEL_TESTS=1"]
fn paddleocr_vl_1_8_matches_python_reference() {
    if std::env::var("SCRY_MODEL_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set SCRY_MODEL_TESTS=1");
        return;
    }
    let device = parse_device("cpu").unwrap();
    let start = Instant::now();
    let model = PaddleOcrVl::from_dir(models_dir().join("paddleocr-vl-1.8"), device)
        .expect("PaddleOCR-VL-1.8 loads from safetensors");
    eprintln!("model loaded in {:.1}s", start.elapsed().as_secs_f64());

    for (crop, task_name, task) in [
        ("crop-text", "ocr", PaddleOcrVlTask::Ocr),
        ("crop-table", "table", PaddleOcrVlTask::Table),
    ] {
        let image = image::open(repo_path(&["tests", "fixtures", &format!("{crop}.png")]))
            .unwrap()
            .into_rgb8();
        let reference_path = repo_path(&[
            "tests",
            "fixtures",
            &format!("{crop}.{task_name}.reference.json"),
        ]);
        let reference: Value =
            serde_json::from_str(&std::fs::read_to_string(reference_path).unwrap()).unwrap();
        let ref_tokens: Vec<u32> = serde_json::from_value(reference["tokens"].clone()).unwrap();
        let ref_text = reference["text"].as_str().unwrap();

        let start = Instant::now();
        let tokens = model
            .generate_tokens(std::slice::from_ref(&image), &[task], MAX_NEW_TOKENS)
            .expect("generation runs")
            .pop()
            .expect("one result per image");
        let elapsed = start.elapsed().as_secs_f64();
        let text = model.decode_tokens_raw(&tokens).unwrap();

        let distance = normalised_edit_distance(&text, ref_text);
        let same_tokens = tokens == ref_tokens;
        eprintln!(
            "{crop}/{task_name}: {} tokens in {elapsed:.1}s ({:.1} tok/s), \
             identical tokens: {same_tokens}, edit distance: {distance:.4}",
            tokens.len(),
            tokens.len() as f64 / elapsed
        );
        if !same_tokens {
            eprintln!("  rust:      {text:?}\n  reference: {ref_text:?}");
        }
        assert!(
            distance <= MAX_EDIT_DISTANCE,
            "{crop}/{task_name}: edit distance {distance:.4} > {MAX_EDIT_DISTANCE}\n\
             rust:      {text:?}\nreference: {ref_text:?}"
        );
    }
}
