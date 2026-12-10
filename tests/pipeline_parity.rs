//! T5.7: the production pipeline end to end against the reference pipeline
//! (tools/reference_pipeline.py: official models through transformers; D-33).
//! Criterion (SPEC §6): normalised edit distance ≤ 0.02, per region and for the whole page.
//!
//! Model test: `SCRY_MODEL_TESTS=1 cargo test --release --test pipeline_parity -- --ignored`.

mod common;

use std::sync::mpsc;
use std::time::Instant;

use common::{fixture, model_tests_enabled, models_dir, normalised_edit_distance};
use oar_ocr_vl::PaddleOcrVlTask;
use scry::device::Device;
use scry::document::Content;
use scry::ingest::discover::{InputFile, InputKind};
use scry::layout::DEFAULT_LAYOUT_THRESHOLD;
use scry::layout::oar::{OarLayoutDetector, PostProcessing};
use scry::pipeline::{Pipeline, PipelineOptions};
use scry::recognize::oar::OarRecognizer;
use serde_json::Value;

const MAX_EDIT_DISTANCE: f64 = 0.02;

fn content_text(content: &Content) -> Option<&str> {
    match content {
        Content::Text { text } | Content::Chart { text } => Some(text),
        Content::Table { html } => Some(html),
        Content::Formula { latex } => Some(latex),
        Content::Figure { .. } => None,
    }
}

fn postprocess(task: &str, raw: &str) -> String {
    let task = match task {
        "ocr" => PaddleOcrVlTask::Ocr,
        "table" => PaddleOcrVlTask::Table,
        "formula" => PaddleOcrVlTask::Formula,
        "chart" => PaddleOcrVlTask::Chart,
        other => panic!("unknown task {other}"),
    };
    task.postprocess(raw.to_owned())
}

#[test]
#[ignore = "model test: needs both models and SCRY_MODEL_TESTS=1"]
fn layout_page_matches_the_reference_pipeline() {
    if model_tests_enabled() {
        check_layout_page(1);
    }
}

/// T7.3: batched recognition (one prefill and joint greedy decoding for several crops, with
/// left padding) must meet the same criterion as one crop at a time.
#[test]
#[ignore = "model test: needs both models and SCRY_MODEL_TESTS=1"]
fn batched_recognition_matches_the_reference_pipeline() {
    if model_tests_enabled() {
        check_layout_page(4);
    }
}

fn check_layout_page(batch_size: usize) {
    let reference: Value = serde_json::from_str(
        &std::fs::read_to_string(fixture("layout-page.pipeline.reference.json")).unwrap(),
    )
    .unwrap();
    let reference = reference["regions"].as_array().unwrap();

    let start = Instant::now();
    let layout = OarLayoutDetector::load(
        &models_dir(),
        Device::Cpu,
        DEFAULT_LAYOUT_THRESHOLD,
        PostProcessing::PaddleX,
    )
    .unwrap();
    let recognizer = OarRecognizer::load(&models_dir(), Device::Cpu).unwrap();
    eprintln!(
        "[batch {batch_size}] models loaded: {:.1}s",
        start.elapsed().as_secs_f64()
    );
    let start = Instant::now();
    let options = PipelineOptions {
        batch_size,
        ..PipelineOptions::default()
    };
    let pipeline = Pipeline::new(&layout, &recognizer, options);
    let input = InputFile {
        path: fixture("layout-page.png"),
        kind: InputKind::Image,
    };
    let (tx, _rx) = mpsc::channel();
    let document = pipeline
        .process_file(0, &input, &tx)
        .expect("pipeline runs");
    eprintln!(
        "[batch {batch_size}] page: {:.1}s",
        start.elapsed().as_secs_f64()
    );

    let regions = &document.pages[0].regions;
    let ours: Vec<&str> = regions.iter().map(|r| r.class.label()).collect();
    let theirs: Vec<&str> = reference
        .iter()
        .map(|r| r["label"].as_str().unwrap())
        .collect();
    assert_eq!(ours, theirs, "same regions in the same reading order");

    let (mut all_ours, mut all_theirs) = (String::new(), String::new());
    for (region, expected) in regions.iter().zip(reference) {
        let ours = content_text(&region.content);
        let theirs = expected["text"]
            .as_str()
            .map(|raw| postprocess(expected["task"].as_str().unwrap(), raw));
        assert_eq!(
            ours.is_some(),
            theirs.is_some(),
            "region {}: recognised on one side only",
            region.order
        );
        if let (Some(ours), Some(theirs)) = (ours, theirs) {
            let distance = normalised_edit_distance(ours, &theirs);
            eprintln!(
                "region {} {:<16} edit distance {distance:.4}",
                region.order,
                region.class.label()
            );
            assert!(
                distance <= MAX_EDIT_DISTANCE,
                "region {}: {distance:.4}\n ours:   {ours}\n theirs: {theirs}",
                region.order
            );
            all_ours.push_str(ours);
            all_ours.push('\n');
            all_theirs.push_str(&theirs);
            all_theirs.push('\n');
        }
    }
    let distance = normalised_edit_distance(&all_ours, &all_theirs);
    eprintln!("whole page: edit distance {distance:.4}");
    assert!(distance <= MAX_EDIT_DISTANCE);
}
