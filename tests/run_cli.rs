//! T5.6 (part 2): `scry <inputs>` end to end through the CLI (SPEC §2.4, §4; D-32).
//! Native-text PDFs need no models, so these run in the normal gate; model paths are
//! exercised by exit-code checks with an empty models directory.

mod common;

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use common::fixture;
use predicates::prelude::*;
use serde_json::Value;

fn scry(models_dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("scry").unwrap();
    cmd.arg("--models-dir")
        .arg(models_dir)
        .env_remove("SCRY_DEVICE")
        .env_remove("SCRY_MODELS_DIR");
    cmd
}

#[test]
fn native_pdf_to_markdown_on_stdout_without_loading_models() {
    let empty = tempfile::tempdir().unwrap();
    scry(empty.path())
        .arg(fixture("text-3page.pdf"))
        .assert()
        .success()
        .stdout(predicate::str::contains("<!-- page 1 -->\n\nPage 1 of 3"))
        .stdout(predicate::str::contains("<!-- page 3 -->\n\nPage 3 of 3\n"));
}

#[test]
fn json_and_text_formats_with_page_selection() {
    let empty = tempfile::tempdir().unwrap();
    let out = scry(empty.path())
        .arg(fixture("text-3page.pdf"))
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["pages"].as_array().unwrap().len(), 3);
    assert_eq!(json["pages"][1]["regions"][0]["source"], "native");
    // The device `auto` picks on this machine: the CPU, or Metal on a Mac (D-40).
    let expected = auto_device().backend_name();
    assert_eq!(json["run"]["devices"]["layout"], expected.as_str());

    scry(empty.path())
        .arg(fixture("text-3page.pdf"))
        .args(["--format", "txt", "--pages", "2"])
        .assert()
        .success()
        .stdout("Page 2 of 3\n");
}

#[test]
fn output_directory_gets_one_file_per_input_with_unique_names() {
    let tmp = tempfile::tempdir().unwrap();
    let other = tmp.path().join("other");
    fs::create_dir_all(&other).unwrap();
    fs::copy(fixture("text-3page.pdf"), other.join("text-3page.pdf")).unwrap();
    let out_dir = tmp.path().join("out dir");
    scry(tmp.path())
        .arg(fixture("text-3page.pdf"))
        .arg(other.join("text-3page.pdf"))
        .arg("-o")
        .arg(&out_dir)
        .assert()
        .success()
        .stdout("");
    let first = fs::read_to_string(out_dir.join("text-3page.md")).unwrap();
    assert!(first.contains("Page 2 of 3"));
    assert!(out_dir.join("text-3page-2.md").is_file());
}

#[test]
fn a_bad_input_is_a_partial_failure_and_the_rest_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let out_dir = tmp.path().join("out");
    scry(tmp.path())
        .arg(fixture("text-3page.pdf"))
        .arg(fixture("corrupt.pdf"))
        .arg("-o")
        .arg(&out_dir)
        .assert()
        .code(3)
        .stderr(predicate::str::contains("corrupt.pdf"));
    assert!(out_dir.join("text-3page.md").is_file());
    assert!(!out_dir.join("corrupt.md").exists());
}

#[test]
fn a_directory_expanding_to_several_files_needs_an_output_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    fs::copy(fixture("text-3page.pdf"), docs.join("a.pdf")).unwrap();
    fs::copy(fixture("text-1page.pdf"), docs.join("b.pdf")).unwrap();
    scry(tmp.path())
        .arg(&docs)
        .arg("--recursive")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--output"));
}

#[test]
fn missing_models_are_exit_4_with_instructions() {
    let empty = tempfile::tempdir().unwrap();
    scry(empty.path())
        .arg(fixture("marker.png"))
        .assert()
        .code(4)
        .stderr(predicate::str::contains("scry models where"));
    scry(empty.path())
        .arg(fixture("text-3page.pdf"))
        .args(["--ocr", "always"])
        .assert()
        .code(4);
}

/// What `--device auto` resolves to on this machine, from the real probes.
fn auto_device() -> scry::device::Device {
    use scry::device::{Requested, probe_system, select};
    select(Requested::Auto, &probe_system()).unwrap().recognize
}

/// `--device gpu` runs on the GPU when this machine has a usable one (Metal on a Mac, CUDA in
/// a `cuda` build), and otherwise fails with exit 5 and a pointer to `scry doctor`.
#[test]
fn gpu_request_uses_a_usable_gpu_or_is_exit_5() {
    let empty = tempfile::tempdir().unwrap();
    let assert = scry(empty.path())
        .arg(fixture("text-3page.pdf"))
        .args(["--device", "gpu", "--progress", "plain"])
        .assert();
    match auto_device() {
        scry::device::Device::Cpu => {
            assert.code(5).stderr(predicate::str::contains("doctor"));
        }
        gpu => {
            assert
                .code(0)
                .stderr(predicate::str::contains(format!("on {gpu}")));
        }
    }
}

#[test]
fn quiet_failure_output_still_reports_errors() {
    let empty = tempfile::tempdir().unwrap();
    scry(empty.path())
        .arg(fixture("notes.txt"))
        .arg("-q")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("not a supported input"));
}

#[test]
fn recognition_batches_only_on_gpus() {
    use scry::cli::run::recognition_batch_size;
    use scry::device::Device;
    // Measured in T7.3: batching gives no gain on the CPU (D-41).
    assert_eq!(recognition_batch_size(Device::Cpu), 1);
    assert_eq!(recognition_batch_size(Device::Cuda { ordinal: 0 }), 4);
    assert_eq!(recognition_batch_size(Device::Metal), 4);
}

// T8.3: -v/-vv turn on diagnostics on stderr (SPEC §4; AGENTS.md §8; D-44).
#[test]
fn verbose_flags_log_diagnostics_to_stderr() {
    let pdf = common::fixture("text-3page.pdf");
    let stderr_for = |flags: &[&str]| {
        let out = assert_cmd::Command::cargo_bin("scry")
            .unwrap()
            .args(flags)
            .arg(&pdf)
            .args(["--pages", "1", "--progress", "plain"])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(
            !String::from_utf8_lossy(&out.stdout).contains("INFO"),
            "logs never reach stdout"
        );
        String::from_utf8(out.stderr).unwrap()
    };
    let quiet = stderr_for(&[]);
    assert!(
        !quiet.contains("INFO") && !quiet.contains("DEBUG"),
        "{quiet}"
    );
    let info = stderr_for(&["-v"]);
    assert!(info.contains("INFO") && info.contains("device"), "{info}");
    assert!(!info.contains("DEBUG"), "{info}");
    let debug = stderr_for(&["-vv"]);
    assert!(
        debug.contains("DEBUG") && debug.contains("text layer"),
        "{debug}"
    );
}

// --save-figures end to end with the real models (D-31, D-48). The input name has a space
// and a non-ASCII letter: the crop is saved under the plain name, and the Markdown link
// percent-encodes it so viewers can resolve it. Run with
// `SCRY_MODEL_TESTS=1 cargo test --release --test run_cli -- --ignored`.
#[test]
#[ignore = "model test: needs models/ and SCRY_MODEL_TESTS=1"]
fn save_figures_writes_crops_and_links_them_from_markdown() {
    if !common::model_tests_enabled() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("field report ü.png");
    fs::copy(fixture("figure-page.png"), &input).unwrap();
    let out = tmp.path().join("out");
    scry(&common::models_dir())
        .args(["--device", "cpu", "-q", "--save-figures", "-o"])
        .arg(&out)
        .arg(&input)
        .assert()
        .success();

    let markdown = fs::read_to_string(out.join("field report ü.md")).unwrap();
    let figures = out.join("field report ü_figures");
    let crops: Vec<_> = fs::read_dir(&figures)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(crops.len(), 1, "one picture on the page: {crops:?}");
    let crop = image::open(figures.join(&crops[0])).unwrap();
    assert!(
        crop.width() > 400 && crop.height() > 250,
        "{}x{}",
        crop.width(),
        crop.height()
    );
    let link = format!("![image](field%20report%20ü_figures/{})", crops[0]);
    assert!(markdown.contains(&link), "{link} missing from:\n{markdown}");
    assert!(markdown.contains("Annual Field Report"), "{markdown}");
}
