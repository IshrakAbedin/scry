//! T2.7: locating model files (flag → env → next to the binary), the manifest format,
//! size/sha256 checks, and `scry models list|verify|where`.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use scry::error::{Error, ExitStatus};
use scry::models::{FileStatus, Manifest, check, require, resolve_models_dir, where_text};

const HELLO_SHA256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

/// A tiny manifest over two fake models; "hello" is 5 bytes with a known sha256.
fn test_manifest() -> Manifest {
    Manifest::parse(&format!(
        r#"
[[model]]
dir = "layout"
repo = "Org/Layout"
revision = "abc123"

[[model]]
dir = "recognizer"
repo = "Org/Recognizer"
revision = "def456"

[[file]]
path = "layout/model.safetensors"
size = 5
sha256 = "{HELLO_SHA256}"

[[file]]
path = "recognizer/weights.bin"
size = 5
sha256 = "{HELLO_SHA256}"
"#
    ))
    .unwrap()
}

fn write(dir: &Path, rel: &str, content: &str) {
    let path = rel
        .split('/')
        .fold(dir.to_path_buf(), |p, part| p.join(part));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// (flag, env, dev fallback, expected models dir)
type Row<'a> = (
    Option<&'a Path>,
    Option<&'a OsStr>,
    Option<&'a Path>,
    PathBuf,
);

#[test]
fn models_dir_resolution_order() {
    let exe_dir = Path::new("opt").join("scry");
    let dev = Path::new("repo").join("models");
    let flag = PathBuf::from("from flag");
    let env = OsStr::new("from env");
    let table: [Row; 6] = [
        (Some(&flag), Some(env), Some(&dev), flag.clone()),
        (None, Some(env), Some(&dev), PathBuf::from("from env")),
        (None, Some(OsStr::new("")), None, exe_dir.join("models")),
        (None, None, None, exe_dir.join("models")),
        // The dev fallback (debug builds) only applies when nothing next to the binary exists,
        // which is the case for these made-up paths.
        (None, None, Some(&dev), dev.clone()),
        (Some(&flag), None, None, flag.clone()),
    ];
    for (flag, env, dev, expected) in table {
        assert_eq!(resolve_models_dir(flag, env, &exe_dir, dev), expected);
    }
}

#[test]
fn builtin_manifest_lists_the_pinned_models() {
    let manifest = Manifest::builtin();
    let dirs: Vec<&str> = manifest.models.iter().map(|m| m.dir.as_str()).collect();
    assert_eq!(dirs, ["paddleocr-vl-1.8", "pp-doclayoutv4"]);
    assert!(manifest.models.iter().all(|m| m.revision.len() == 40));
    assert!(manifest.files.iter().all(|f| f.sha256.len() == 64));
    assert!(
        manifest
            .files
            .iter()
            .any(|f| f.path == "pp-doclayoutv4/model.safetensors")
    );
}

#[test]
fn manifest_rejects_files_outside_a_model_dir() {
    let err = Manifest::parse(
        r#"
[[model]]
dir = "layout"
repo = "Org/Layout"
revision = "abc"

[[file]]
path = "elsewhere/x.bin"
size = 1
sha256 = "00"
"#,
    )
    .unwrap_err();
    assert!(err.to_string().contains("elsewhere/x.bin"), "{err}");
}

#[test]
fn check_reports_each_file_status() {
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models dir ü");
    write(&models, "layout/model.safetensors", "hello");
    write(&models, "recognizer/weights.bin", "HELLO");

    let manifest = test_manifest();
    let listed = check(&models, &manifest, false);
    assert_eq!(listed[0].status, FileStatus::SizeOk);
    assert_eq!(
        listed[1].status,
        FileStatus::SizeOk,
        "same size, hash not checked by list"
    );

    let verified = check(&models, &manifest, true);
    assert_eq!(verified[0].status, FileStatus::Verified);
    assert!(matches!(
        verified[1].status,
        FileStatus::HashMismatch { .. }
    ));

    write(&models, "recognizer/weights.bin", "too long");
    assert_eq!(
        check(&models, &manifest, true)[1].status,
        FileStatus::WrongSize { actual: 8 }
    );
    fs::remove_file(models.join("layout").join("model.safetensors")).unwrap();
    assert_eq!(
        check(&models, &manifest, true)[0].status,
        FileStatus::Missing
    );
}

#[test]
fn require_returns_the_model_dir_or_an_actionable_error() {
    let tmp = tempfile::tempdir().unwrap();
    let manifest = test_manifest();
    let err = require(tmp.path(), &manifest, "layout").unwrap_err();
    assert!(matches!(err, Error::ModelMissing { .. }), "{err}");
    assert_eq!(err.exit_status(), ExitStatus::MissingResources);
    assert!(err.hint().unwrap().contains("scry models where"));

    write(tmp.path(), "layout/model.safetensors", "hello");
    assert_eq!(
        require(tmp.path(), &manifest, "layout").unwrap(),
        tmp.path().join("layout")
    );
}

#[test]
fn where_text_gives_source_destination_and_size() {
    let dir = Path::new("models");
    let text = where_text(dir, &test_manifest());
    assert!(
        text.contains("https://huggingface.co/Org/Layout/tree/abc123"),
        "{text}"
    );
    assert!(
        text.contains(&dir.join("layout").display().to_string()),
        "{text}"
    );
    assert!(
        text.contains("10 B") || text.contains("5 B"),
        "sizes are shown: {text}"
    );
}

#[test]
fn cli_models_verify_on_empty_dir_exits_4() {
    let tmp = tempfile::tempdir().unwrap();
    Command::cargo_bin("scry")
        .unwrap()
        .args(["models", "verify"])
        .env("SCRY_MODELS_DIR", tmp.path())
        .assert()
        .code(4)
        .stdout(predicate::str::contains("missing"))
        .stdout(predicate::str::contains("pp-doclayoutv4"));
}

#[test]
fn cli_models_list_and_where_exit_0() {
    let tmp = tempfile::tempdir().unwrap();
    Command::cargo_bin("scry")
        .unwrap()
        .args(["--models-dir"])
        .arg(tmp.path())
        .args(["models", "list"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("paddleocr-vl-1.8"));
    Command::cargo_bin("scry")
        .unwrap()
        .args(["models", "where"])
        .env("SCRY_MODELS_DIR", tmp.path())
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "https://huggingface.co/PaddlePaddle/PaddleOCR-VL-1.8/tree/",
        ));
}
