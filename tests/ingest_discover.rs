//! T3.5: turning CLI inputs into a batch of files, and running the batch with per-file
//! failures (SPEC §2.1, §4; D-23).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use scry::error::{Error, ExitStatus};
use scry::events::{FileOutcome, ProgressEvent};
use scry::ingest::discover::{InputFile, InputKind, discover, run_batch};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// A temp tree:
/// docs/b.pdf, docs/a.PNG, docs/notes.txt, docs/sub/c.jpg, docs/sub/deeper/d.tiff
fn tree() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    fs::create_dir_all(docs.join("sub").join("deeper")).unwrap();
    fs::copy(fixture("text-3page.pdf"), docs.join("b.pdf")).unwrap();
    fs::copy(fixture("marker.png"), docs.join("a.PNG")).unwrap();
    fs::copy(fixture("notes.txt"), docs.join("notes.txt")).unwrap();
    fs::copy(fixture("marker-exif6.jpg"), docs.join("sub").join("c.jpg")).unwrap();
    fs::copy(
        fixture("multipage-3.tiff"),
        docs.join("sub").join("deeper").join("d.tiff"),
    )
    .unwrap();
    tmp
}

fn ok_paths(entries: &[Result<InputFile, Error>], root: &Path) -> Vec<String> {
    entries
        .iter()
        .filter_map(|e| e.as_ref().ok())
        .map(|f| {
            let rel = f.path.strip_prefix(root).unwrap_or(&f.path);
            rel.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect()
}

#[test]
fn explicit_files_keep_their_order_and_kind_comes_from_content() {
    let tmp = tempfile::tempdir().unwrap();
    let misnamed = tmp.path().join("scan.jpg");
    fs::copy(fixture("text-1page.pdf"), &misnamed).unwrap();
    let entries = discover(
        &[
            fixture("marker.png"),
            misnamed.clone(),
            fixture("marker.webp"),
        ],
        false,
    );
    let kinds: Vec<_> = entries.iter().map(|e| e.as_ref().unwrap().kind).collect();
    assert_eq!(kinds, [InputKind::Image, InputKind::Pdf, InputKind::Image]);
    assert_eq!(entries[1].as_ref().unwrap().path, misnamed);
}

#[test]
fn directory_with_recursive_finds_supported_files_sorted() {
    let tmp = tree();
    let entries = discover(&[tmp.path().join("docs")], true);
    assert_eq!(
        ok_paths(&entries, tmp.path()),
        [
            "docs/a.PNG",
            "docs/b.pdf",
            "docs/sub/c.jpg",
            "docs/sub/deeper/d.tiff"
        ]
    );
    assert!(
        entries.iter().all(Result::is_ok),
        "notes.txt in a directory is skipped"
    );
}

#[test]
fn directory_without_recursive_is_a_per_input_error() {
    let tmp = tree();
    let entries = discover(&[tmp.path().join("docs"), fixture("marker.png")], false);
    assert_eq!(entries.len(), 2);
    let err = entries[0].as_ref().unwrap_err();
    assert!(matches!(err, Error::Input { .. }), "{err:?}");
    assert!(err.to_string().contains("--recursive"), "{err}");
    assert!(entries[1].is_ok());
}

#[test]
fn bad_explicit_inputs_are_per_input_errors() {
    let missing = fixture("nope.pdf");
    let entries = discover(
        &[fixture("notes.txt"), missing, fixture("empty.png")],
        false,
    );
    let messages: Vec<String> = entries
        .iter()
        .map(|e| e.as_ref().unwrap_err().to_string())
        .collect();
    assert!(
        messages[0].contains("not a supported input"),
        "{}",
        messages[0]
    );
    assert!(messages[1].contains("does not exist"), "{}", messages[1]);
    assert!(messages[2].contains("empty"), "{}", messages[2]);
}

#[test]
fn the_same_file_given_twice_is_processed_once() {
    let tmp = tree();
    let docs = tmp.path().join("docs");
    let entries = discover(
        &[
            docs.join("b.pdf"),
            docs.clone(),
            docs.join(".").join("b.pdf"),
        ],
        true,
    );
    assert_eq!(
        ok_paths(&entries, tmp.path()),
        [
            "docs/b.pdf",
            "docs/a.PNG",
            "docs/sub/c.jpg",
            "docs/sub/deeper/d.tiff"
        ]
    );
}

#[test]
fn empty_directory_is_an_error_not_a_silent_success() {
    let tmp = tempfile::tempdir().unwrap();
    let entries = discover(&[tmp.path().to_path_buf()], true);
    assert_eq!(entries.len(), 1);
    assert!(
        entries[0]
            .as_ref()
            .unwrap_err()
            .to_string()
            .contains("no supported files")
    );
}

fn done() -> FileOutcome {
    FileOutcome::Done {
        output: None,
        pages: 1,
        regions: 0,
    }
}

fn finished(events: &[ProgressEvent]) -> Vec<(usize, bool)> {
    events
        .iter()
        .filter_map(|e| match e {
            ProgressEvent::FileFinished { file, outcome, .. } => {
                Some((*file, matches!(outcome, FileOutcome::Done { .. })))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn batch_continues_past_failures_and_reports_partial() {
    let entries = discover(
        &[
            fixture("marker.png"),
            fixture("notes.txt"),
            fixture("marker.bmp"),
        ],
        false,
    );
    let (tx, rx) = mpsc::channel();
    let mut seen = Vec::new();
    let status = run_batch(entries, &tx, |index, file| {
        seen.push(index);
        if file.path.ends_with("marker.bmp") {
            Err(Error::Input {
                path: file.path.clone(),
                message: "could not decode".into(),
            })
        } else {
            Ok(done())
        }
    });
    drop(tx);
    let events: Vec<_> = rx.iter().collect();
    assert_eq!(status, ExitStatus::Partial);
    assert_eq!(seen, [0, 2], "discovery failures are never processed");
    assert_eq!(finished(&events), [(0, true), (1, false), (2, false)]);
    assert!(matches!(
        events.last(),
        Some(ProgressEvent::RunFinished {
            succeeded: 1,
            failed: 2,
            ..
        })
    ));
}

#[test]
fn batch_exit_codes() {
    let run = |fail: &[bool]| {
        let file = discover(&[fixture("marker.png")], false).remove(0).unwrap();
        let entries: Vec<Result<InputFile, Error>> =
            fail.iter().map(|_| Ok(file.clone())).collect();
        let (tx, _rx) = mpsc::channel();
        run_batch(entries, &tx, |i, f| {
            if fail[i] {
                Err(Error::Input {
                    path: f.path.clone(),
                    message: "x".into(),
                })
            } else {
                Ok(done())
            }
        })
    };
    assert_eq!(run(&[false, false]), ExitStatus::Success);
    assert_eq!(run(&[true, true]), ExitStatus::Failure);
    assert_eq!(run(&[false, true]), ExitStatus::Partial);
}

#[test]
fn missing_models_stop_the_batch_with_exit_4() {
    let entries = discover(&[fixture("marker.png"), fixture("marker.bmp")], false);
    let (tx, rx) = mpsc::channel();
    let mut calls = 0;
    let status = run_batch(entries, &tx, |_, _| {
        calls += 1;
        Err(Error::ModelMissing {
            model: "pp-doclayoutv4".into(),
            path: PathBuf::from("models"),
        })
    });
    drop(tx);
    assert_eq!(status, ExitStatus::MissingResources);
    assert_eq!(calls, 1, "the same failure would repeat for every file");
    assert!(matches!(
        rx.iter().last(),
        Some(ProgressEvent::RunFinished { .. })
    ));
}
