//! T2.8: `scry doctor` builds its report from probe traits; the plain output is snapshot-tested
//! with fake probes so it is identical on every machine.

use std::path::PathBuf;

use assert_cmd::Command;
use predicates::prelude::*;
use scry::device::{Backend, GpuCandidate, Probes};
use scry::doctor::{DoctorProbes, LibraryStatus, build_report};
use scry::error::ExitStatus;
use scry::models::{FileEntry, FileReport, FileStatus};
use scry::ui::doctor::{render_plain, render_rich};

struct Fake {
    gpus: Probes,
    pdfium: LibraryStatus,
    models: Vec<FileReport>,
}

impl DoctorProbes for Fake {
    fn gpus(&self) -> Probes {
        self.gpus.clone()
    }
    fn pdfium(&self) -> LibraryStatus {
        self.pdfium.clone()
    }
    fn models(&self) -> Vec<FileReport> {
        self.models.clone()
    }
}

fn file(path: &str, size: u64, status: FileStatus) -> FileReport {
    FileReport {
        entry: FileEntry {
            path: path.into(),
            size,
            sha256: "0".repeat(64),
        },
        path: PathBuf::from(path),
        status,
    }
}

fn healthy_cuda() -> Fake {
    Fake {
        gpus: Probes {
            compiled: vec![Backend::Cuda],
            gpus: vec![GpuCandidate::Cuda {
                ordinal: 0,
                name: "NVIDIA GeForce RTX 4070".into(),
                compute_capability: (8, 9),
                init: Ok(()),
            }],
        },
        pdfium: LibraryStatus::Found {
            path: PathBuf::from("pdfium.dll"),
        },
        models: vec![
            file(
                "paddleocr-vl-1.8/model.safetensors",
                1_917_255_968,
                FileStatus::SizeOk,
            ),
            file(
                "pp-doclayoutv4/model.safetensors",
                137_713_624,
                FileStatus::SizeOk,
            ),
        ],
    }
}

fn broken_old_gpu() -> Fake {
    Fake {
        gpus: Probes {
            compiled: vec![Backend::Cuda],
            gpus: vec![GpuCandidate::Cuda {
                ordinal: 0,
                name: "NVIDIA GeForce GTX 1060".into(),
                compute_capability: (6, 1),
                init: Ok(()),
            }],
        },
        pdfium: LibraryStatus::Missing {
            searched: vec![PathBuf::from("pdfium.dll")],
        },
        models: vec![
            file(
                "paddleocr-vl-1.8/model.safetensors",
                1_917_255_968,
                FileStatus::Missing,
            ),
            file(
                "pp-doclayoutv4/model.safetensors",
                137_713_624,
                FileStatus::WrongSize { actual: 1000 },
            ),
        ],
    }
}

#[test]
fn healthy_machine_report() {
    let report = build_report(
        &healthy_cuda(),
        &PathBuf::from("models"),
        "0.0.0-test",
        "linux x86_64",
    );
    assert_eq!(report.exit_status(), ExitStatus::Success);
    insta::assert_snapshot!("doctor_healthy", render_plain(&report));
}

#[test]
fn broken_machine_report() {
    let report = build_report(
        &broken_old_gpu(),
        &PathBuf::from("models"),
        "0.0.0-test",
        "windows x86_64",
    );
    assert_eq!(report.exit_status(), ExitStatus::MissingResources);
    insta::assert_snapshot!("doctor_broken", render_plain(&report));
}

#[test]
fn plain_output_is_ascii_without_escape_codes() {
    for fake in [healthy_cuda(), broken_old_gpu()] {
        let text = render_plain(&build_report(&fake, &PathBuf::from("models"), "0", "x"));
        assert!(text.is_ascii(), "{text}");
        assert!(!text.contains('\u{1b}'));
    }
}

#[test]
fn cli_doctor_runs_and_reports_missing_models() {
    let tmp = tempfile::tempdir().unwrap();
    Command::cargo_bin("scry")
        .unwrap()
        .arg("doctor")
        .env("SCRY_MODELS_DIR", tmp.path())
        .assert()
        .code(4)
        .stdout(predicate::str::contains("PDFium"))
        .stdout(predicate::str::contains("MISSING"))
        .stdout(predicate::str::contains("scry models where"));
}

// T6.6: the rich checklist (D-39).

#[test]
fn rich_healthy_report() {
    let report = build_report(
        &healthy_cuda(),
        &PathBuf::from("models"),
        "0.0.0-test",
        "linux x86_64",
    );
    insta::assert_snapshot!("doctor_rich_healthy", render_rich(&report, false));
}

#[test]
fn rich_broken_report() {
    let report = build_report(
        &broken_old_gpu(),
        &PathBuf::from("models"),
        "0.0.0-test",
        "windows x86_64",
    );
    insta::assert_snapshot!("doctor_rich_broken", render_rich(&report, false));
}

#[test]
fn rich_report_colours_only_when_asked() {
    let report = build_report(&broken_old_gpu(), &PathBuf::from("models"), "0", "x");
    assert!(render_rich(&report, true).contains("\u{1b}["));
    assert!(!render_rich(&report, false).contains('\u{1b}'));
}
