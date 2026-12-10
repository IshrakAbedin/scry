//! T6.5: the summary table, error boxes with hints, and the narrow fallback (SPEC §5; D-38).

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::events::scripted_run;
use common::screen::screen;
use scry::events::{FileOutcome, ProgressEvent};
use scry::ui::Renderer;
use scry::ui::rich::{RichOptions, RichRenderer, error_box, pages_per_second};

fn options(width: u16) -> RichOptions {
    RichOptions {
        version: "0.1.0".into(),
        models: vec!["PP-DocLayoutV4 129c3f7".into()],
        color: false,
        width,
    }
}

fn final_screen(events: &[ProgressEvent], width: u16) -> String {
    let mut out = Vec::new();
    {
        let mut renderer = RichRenderer::new(&mut out, options(width), Box::new(|| Duration::ZERO));
        for e in events {
            renderer.render(e);
        }
        renderer.finish();
    }
    screen(&out)
}

fn widths_below(text: &str, width: u16) {
    for line in text.lines() {
        assert!(
            console::measure_text_width(line) < usize::from(width),
            "{line:?} too wide for {width}"
        );
    }
}

#[test]
fn final_screen_has_error_box_and_summary_table() {
    let shown = final_screen(&scripted_run(), 100);
    insta::assert_snapshot!("summary_final", shown);
    assert!(
        shown.contains("╭") && shown.contains("╰"),
        "the failure is boxed"
    );
    assert!(shown.contains("Pages/s"), "the summary is a table");
    widths_below(&shown.lines().skip(3).collect::<Vec<_>>().join("\n"), 100);
}

#[test]
fn narrow_final_screen_has_no_boxes_or_table() {
    let shown = final_screen(&scripted_run(), 40);
    insta::assert_snapshot!("summary_narrow_final", shown);
    assert!(!shown.contains('╭') && !shown.contains("Pages/s"));
    assert!(
        shown.contains("Check that the file opens"),
        "the hint is kept"
    );
    assert!(shown.contains("1 of 2 files"));
}

#[test]
fn table_too_wide_for_the_terminal_falls_back_to_lines() {
    let deep: PathBuf = [
        "a-long-directory",
        "with-another-long-directory",
        "and-a-long-name.pdf",
    ]
    .iter()
    .collect();
    let output: PathBuf = [
        "some-output-directory",
        "with-another-long-directory",
        "and-a-long-name.md",
    ]
    .iter()
    .collect();
    let events = vec![
        ProgressEvent::FileStarted {
            file: 0,
            path: deep,
            pages: 1,
        },
        ProgressEvent::FileFinished {
            file: 0,
            outcome: FileOutcome::Done {
                output: Some(output),
                pages: 1,
                regions: 2,
            },
            elapsed: Duration::from_secs(3),
        },
        ProgressEvent::RunFinished {
            succeeded: 1,
            failed: 0,
            elapsed: Duration::from_secs(3),
        },
    ];
    let shown = final_screen(&events, 70);
    assert!(!shown.contains("Pages/s"), "{shown}");
    assert!(shown.contains("1 page, 2 regions"), "{shown}");
}

#[test]
fn error_boxes_wrap_to_the_width() {
    let message = "Layout model not found at models/pp-doclayoutv4/. The directory exists but model.safetensors is missing.";
    let hint = "Run `scry models where` for download instructions.";
    let boxed = error_box("error", message, Some(hint), 60, false).join("\n");
    insta::assert_snapshot!("error_box_60", boxed);
    widths_below(&boxed, 60);
    let rows: Vec<usize> = boxed.lines().map(console::measure_text_width).collect();
    assert!(
        rows.windows(2).all(|w| w[0] == w[1]),
        "all box rows have the same width: {rows:?}"
    );
}

#[test]
fn narrow_error_is_plain_lines() {
    let lines = error_box(
        "error",
        "no usable GPU",
        Some("Use `--device auto`."),
        40,
        false,
    );
    assert_eq!(
        lines,
        vec![
            "✗ no usable GPU".to_owned(),
            "  Use `--device auto`.".to_owned()
        ]
    );
}

#[test]
fn pages_per_second_formatting() {
    assert_eq!(pages_per_second(2, Duration::from_millis(64_400)), "0.03");
    assert_eq!(pages_per_second(12, Duration::from_secs(4)), "3.00");
    assert_eq!(pages_per_second(300, Duration::from_secs(10)), "30.0");
    assert_eq!(pages_per_second(5, Duration::ZERO), "—");
}
