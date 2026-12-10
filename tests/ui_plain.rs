//! T6.2: the plain renderer (and quiet mode), snapshot-tested from scripted events
//! (SPEC §5; D-35).

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::events::scripted_run;
use scry::events::{FileOutcome, ProgressEvent};
use scry::ui::Renderer;
use scry::ui::plain::{PlainRenderer, format_duration};

fn render(quiet: bool, events: &[ProgressEvent]) -> String {
    let mut out = Vec::new();
    {
        let mut renderer = PlainRenderer::new(&mut out, quiet, "0.1.0");
        for e in events {
            renderer.render(e);
        }
        renderer.tick(Duration::from_secs(3));
        renderer.finish();
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn plain_snapshot() {
    insta::assert_snapshot!("plain_run", render(false, &scripted_run()));
}

#[test]
fn quiet_shows_only_failures() {
    insta::assert_snapshot!("quiet_run", render(true, &scripted_run()));
}

#[test]
fn plain_output_has_no_ansi_codes() {
    assert!(!render(false, &scripted_run()).contains('\u{1b}'));
}

#[test]
fn stdout_output_is_named() {
    let events = [
        ProgressEvent::FileStarted {
            file: 0,
            path: PathBuf::from("a.png"),
            pages: 1,
        },
        ProgressEvent::FileFinished {
            file: 0,
            outcome: FileOutcome::Done {
                output: None,
                pages: 1,
                regions: 0,
            },
            elapsed: Duration::from_millis(1500),
        },
    ];
    assert_eq!(
        render(false, &events),
        "[1/1] a.png (1 page)\n[1/1] done: 1 page, 0 regions -> stdout (1.5s)\n"
    );
}

#[test]
fn durations_read_naturally() {
    assert_eq!(format_duration(Duration::from_millis(4)), "4ms");
    assert_eq!(format_duration(Duration::from_millis(420)), "0.4s");
    assert_eq!(format_duration(Duration::from_millis(61_250)), "1m 01s");
    assert_eq!(format_duration(Duration::from_secs(3725)), "1h 02m");
}
