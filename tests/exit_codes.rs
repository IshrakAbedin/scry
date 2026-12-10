//! T2.2: library errors map to the exit codes of SPEC §4.
//! 0 success · 1 runtime failure · 2 usage error · 3 partial failure ·
//! 4 missing models or libraries · 5 GPU requested but unavailable.

use std::path::PathBuf;

use assert_cmd::Command;
use scry::error::{Error, ExitStatus};
use scry::ingest::pdfium::PdfError;

#[test]
fn exit_status_codes_match_spec() {
    let table = [
        (ExitStatus::Success, 0),
        (ExitStatus::Failure, 1),
        (ExitStatus::Usage, 2),
        (ExitStatus::Partial, 3),
        (ExitStatus::MissingResources, 4),
        (ExitStatus::GpuUnavailable, 5),
    ];
    for (status, code) in table {
        assert_eq!(status.code(), code, "{status:?}");
    }
}

#[test]
fn errors_map_to_exit_statuses() {
    let table: Vec<(Error, ExitStatus)> = vec![
        (
            Error::ModelMissing {
                model: "pp-doclayoutv4".into(),
                path: PathBuf::from("models").join("pp-doclayoutv4"),
            },
            ExitStatus::MissingResources,
        ),
        (
            Error::Pdf(PdfError::LibraryNotFound { searched: vec![] }),
            ExitStatus::MissingResources,
        ),
        (
            Error::GpuUnavailable {
                reason: "GTX 1060 has compute capability 6.1; 8.0 or newer is required".into(),
            },
            ExitStatus::GpuUnavailable,
        ),
        (
            Error::Input {
                path: PathBuf::from("broken.png"),
                message: "not a supported image".into(),
            },
            ExitStatus::Failure,
        ),
        (
            Error::Pdf(PdfError::PageOutOfRange { page: 9, count: 2 }),
            ExitStatus::Failure,
        ),
        (
            Error::Inference {
                stage: "layout",
                message: "tensor shape mismatch".into(),
            },
            ExitStatus::Failure,
        ),
        (
            Error::Usage("--pages: `3-1` is not a valid range".into()),
            ExitStatus::Usage,
        ),
    ];
    for (error, expected) in table {
        assert_eq!(error.exit_status(), expected, "{error}");
    }
}

#[test]
fn batch_outcome_maps_to_exit_status() {
    // (succeeded, failed) -> status
    let table = [
        ((3, 0), ExitStatus::Success),
        ((2, 1), ExitStatus::Partial),
        ((0, 2), ExitStatus::Failure),
        ((0, 0), ExitStatus::Success),
    ];
    for ((ok, failed), expected) in table {
        assert_eq!(
            ExitStatus::for_batch(ok, failed),
            expected,
            "{ok} ok, {failed} failed"
        );
    }
}

#[test]
fn missing_model_error_says_what_to_do() {
    let error = Error::ModelMissing {
        model: "pp-doclayoutv4".into(),
        path: PathBuf::from("models").join("pp-doclayoutv4"),
    };
    let message = error.to_string();
    assert!(message.contains("pp-doclayoutv4"), "{message}");
    let hint = error.hint().expect("missing models have a hint");
    assert!(hint.contains("scry models where"), "{hint}");
}

#[test]
fn unknown_flag_is_a_usage_error() {
    Command::cargo_bin("scry")
        .unwrap()
        .arg("--definitely-not-a-flag")
        .assert()
        .code(2);
}
