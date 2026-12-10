//! T5.1: the `Recognizer` seam, its fake, and which task prompt each region class gets
//! (SPEC §2.3; D-26: the official PaddleOCR-VL mapping).

use image::RgbImage;
use scry::document::{Content, RegionClass};
use scry::error::Error;
use scry::recognize::{FakeRecognizer, Recognizer, Task, content_for, task_for};

#[test]
fn class_to_task_follows_the_official_pipeline() {
    assert_eq!(task_for(RegionClass::Table), Some(Task::Table));
    assert_eq!(task_for(RegionClass::Chart), Some(Task::Chart));
    assert_eq!(task_for(RegionClass::DisplayFormula), Some(Task::Formula));
    assert_eq!(task_for(RegionClass::InlineFormula), Some(Task::Formula));
    assert_eq!(task_for(RegionClass::FormulaNumber), Some(Task::Text));
    for visual in [
        RegionClass::Image,
        RegionClass::HeaderImage,
        RegionClass::FooterImage,
        RegionClass::Seal,
    ] {
        assert_eq!(task_for(visual), None, "{visual:?} is a figure placeholder");
    }
    let special = [
        RegionClass::Table,
        RegionClass::Chart,
        RegionClass::DisplayFormula,
        RegionClass::InlineFormula,
        RegionClass::Image,
        RegionClass::HeaderImage,
        RegionClass::FooterImage,
        RegionClass::Seal,
    ];
    for class in RegionClass::ALL.iter().filter(|c| !special.contains(c)) {
        assert_eq!(task_for(*class), Some(Task::Text), "{class:?}");
    }
}

#[test]
fn prompts_are_the_model_prompts() {
    assert_eq!(Task::Text.prompt(), "OCR:");
    assert_eq!(Task::Table.prompt(), "Table Recognition:");
    assert_eq!(Task::Formula.prompt(), "Formula Recognition:");
    assert_eq!(Task::Chart.prompt(), "Chart Recognition:");
}

#[test]
fn recognised_output_becomes_typed_content() {
    assert_eq!(
        content_for(Some(Task::Text), "hi".into()),
        Content::Text { text: "hi".into() }
    );
    assert_eq!(
        content_for(Some(Task::Table), "<table></table>".into()),
        Content::Table {
            html: "<table></table>".into()
        }
    );
    assert_eq!(
        content_for(Some(Task::Formula), "x^2".into()),
        Content::Formula {
            latex: "x^2".into()
        }
    );
    assert_eq!(
        content_for(Some(Task::Chart), "a|b".into()),
        Content::Chart { text: "a|b".into() }
    );
    assert_eq!(
        content_for(None, String::new()),
        Content::Figure { path: None }
    );
}

#[test]
fn fake_answers_per_task_and_records_calls() {
    let fake =
        FakeRecognizer::new(|crop, task| format!("{task:?} {}x{}", crop.width(), crop.height()));
    assert_eq!(
        fake.recognize(&RgbImage::new(30, 10), Task::Text).unwrap(),
        "Text 30x10"
    );
    assert_eq!(
        fake.recognize(&RgbImage::new(5, 6), Task::Table).unwrap(),
        "Table 5x6"
    );
    assert_eq!(
        fake.calls(),
        [((30, 10), Task::Text), ((5, 6), Task::Table)]
    );
}

#[test]
fn failing_fake_gives_a_recognize_stage_error() {
    let fake = FakeRecognizer::failing("decoder exploded");
    let err = fake
        .recognize(&RgbImage::new(1, 1), Task::Text)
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
    assert!(err.to_string().contains("decoder exploded"));
}

#[test]
fn recognizers_are_send_sync_trait_objects() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn Recognizer>();
}
