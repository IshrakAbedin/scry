//! T5.2: the `oar-ocr-vl` PaddleOCR-VL-1.8 backend behind `Recognizer` (SPEC §2.3; D-27).
//! Replaces the S3 spike: parity now goes through the production adapter, including the
//! model's own post-processing (tables to HTML).
//!
//! Model tests: `SCRY_MODEL_TESTS=1 cargo test --release --test recognize_backend -- --ignored`.

mod common;

use std::time::Instant;

use common::{fixture, model_tests_enabled, models_dir, normalised_edit_distance};
use oar_ocr_vl::PaddleOcrVlTask;
use scry::device::Device;
use scry::error::{Error, ExitStatus};
use scry::recognize::oar::{DEFAULT_MAX_NEW_TOKENS, OarRecognizer};
use scry::recognize::{Recognizer, Task};
use serde_json::Value;

const MAX_EDIT_DISTANCE: f64 = 0.02;

#[test]
fn edit_distance_helper_is_correct() {
    assert_eq!(normalised_edit_distance("", ""), 0.0);
    assert_eq!(normalised_edit_distance("abcd", "abcd"), 0.0);
    assert_eq!(normalised_edit_distance("abcd", "abxd"), 0.25);
    assert_eq!(normalised_edit_distance("kitten", "sitting"), 3.0 / 7.0);
}

#[test]
fn our_prompts_are_the_backend_prompts() {
    for (ours, theirs) in [
        (Task::Text, PaddleOcrVlTask::Ocr),
        (Task::Table, PaddleOcrVlTask::Table),
        (Task::Formula, PaddleOcrVlTask::Formula),
        (Task::Chart, PaddleOcrVlTask::Chart),
    ] {
        assert_eq!(ours.prompt(), theirs.prompt());
    }
}

#[test]
fn token_limit_matches_the_official_page_parser() {
    assert_eq!(DEFAULT_MAX_NEW_TOKENS, 4096);
}

#[test]
fn missing_model_files_are_exit_4() {
    let empty = tempfile::tempdir().unwrap();
    let err = OarRecognizer::load(empty.path(), Device::Cpu).expect_err("empty models dir");
    assert!(
        matches!(&err, Error::ModelMissing { model, .. } if model == "paddleocr-vl-1.8"),
        "{err:?}"
    );
    assert_eq!(err.exit_status(), ExitStatus::MissingResources);
}

#[test]
#[ignore = "model test: needs models/paddleocr-vl-1.8 and SCRY_MODEL_TESTS=1"]
fn production_adapter_matches_the_python_reference() {
    if !model_tests_enabled() {
        return;
    }
    let start = Instant::now();
    let recognizer =
        OarRecognizer::load(&models_dir(), Device::Cpu).expect("PaddleOCR-VL-1.8 loads");
    eprintln!("model loaded in {:.1}s", start.elapsed().as_secs_f64());
    let recognizer: &dyn Recognizer = &recognizer;

    for (crop, reference, task, backend_task) in [
        (
            "crop-text.png",
            "crop-text.ocr.reference.json",
            Task::Text,
            PaddleOcrVlTask::Ocr,
        ),
        (
            "crop-table.png",
            "crop-table.table.reference.json",
            Task::Table,
            PaddleOcrVlTask::Table,
        ),
    ] {
        let image = image::open(fixture(crop)).unwrap().into_rgb8();
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(fixture(reference)).unwrap()).unwrap();
        // The reference is the raw decoded text; production output is post-processed.
        let expected = backend_task.postprocess(json["text"].as_str().unwrap().to_owned());

        let start = Instant::now();
        let ours = recognizer
            .recognize(&image, task)
            .expect("recognition runs");
        let distance = normalised_edit_distance(&ours, &expected);
        eprintln!(
            "{crop}: {:.1}s, edit distance {distance:.4}\n  ours: {ours:?}",
            start.elapsed().as_secs_f64()
        );
        assert!(
            distance <= MAX_EDIT_DISTANCE,
            "{crop}: {distance:.4}\n ours: {ours}\n expected: {expected}"
        );
        if task == Task::Table {
            assert!(
                ours.contains("<table") && ours.contains("<td"),
                "tables come out as HTML: {ours}"
            );
        }
    }
}
