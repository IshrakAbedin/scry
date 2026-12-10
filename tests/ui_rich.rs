//! T6.4: the rich renderer, tested through a virtual screen (SPEC §5; D-37).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use common::events::scripted_run;
use common::screen::{has_color, screen};
use scry::events::ProgressEvent;
use scry::ui::Renderer;
use scry::ui::rich::{RichOptions, RichRenderer};

fn options(color: bool, width: u16) -> RichOptions {
    RichOptions {
        version: "0.1.0".into(),
        models: vec![
            "PP-DocLayoutV4 129c3f7".into(),
            "PaddleOCR-VL-1.8 104b2c0".into(),
        ],
        color,
        width,
    }
}

/// A clock that advances 250 ms per event, so elapsed times and spinner frames vary.
fn run(
    events: &[ProgressEvent],
    opts: RichOptions,
    stop_after: Option<usize>,
    finish: bool,
) -> Vec<u8> {
    let millis = Arc::new(AtomicU64::new(0));
    let clock_millis = Arc::clone(&millis);
    let mut out = Vec::new();
    {
        let clock = move || Duration::from_millis(clock_millis.load(Ordering::SeqCst));
        let mut renderer = RichRenderer::new(&mut out, opts, Box::new(clock));
        for event in events.iter().take(stop_after.unwrap_or(events.len())) {
            millis.fetch_add(250, Ordering::SeqCst);
            renderer.render(event);
        }
        renderer.tick(Duration::from_millis(millis.load(Ordering::SeqCst) + 80));
        if finish {
            renderer.finish();
        }
    }
    out
}

#[test]
fn mid_run_screen_shows_status_tree_and_bars() {
    // Stop after the first region_recognized: recognizing 1/2 on page 1.
    let out = run(&scripted_run(), options(false, 100), Some(12), false);
    insta::assert_snapshot!("rich_mid_run", screen(&out));
}

#[test]
fn final_screen_keeps_only_committed_lines() {
    let out = run(&scripted_run(), options(false, 100), None, true);
    insta::assert_snapshot!("rich_final", screen(&out));
}

#[test]
fn narrow_terminals_drop_the_tree_and_fit_the_width() {
    let out = run(&scripted_run(), options(false, 40), Some(12), false);
    let shown = screen(&out);
    insta::assert_snapshot!("rich_narrow_mid_run", shown);
    assert!(!shown.contains('⎿'));
    for line in live_lines(&shown) {
        assert!(
            console::measure_text_width(line) < 40,
            "{line:?} is wider than 40 columns"
        );
    }
    let status = live_lines(&shown)[0];
    assert!(
        status.contains("0/2 pages"),
        "counts survive narrowing: {status:?}"
    );
}

/// The live area: everything after the 3 committed lines (header, models, note). Committed
/// lines are printed once and may wrap; live lines are redrawn and must never wrap.
fn live_lines(shown: &str) -> Vec<&str> {
    shown.lines().skip(3).collect()
}

#[test]
fn live_lines_fit_the_terminal_width() {
    for width in [70, 100] {
        let out = run(&scripted_run(), options(false, width), Some(12), false);
        let shown = screen(&out);
        for line in live_lines(&shown) {
            assert!(
                console::measure_text_width(line) < usize::from(width),
                "{line:?}"
            );
        }
    }
}

#[test]
fn long_paths_are_shortened_from_the_left() {
    use std::path::PathBuf;
    let long = PathBuf::from("a-very-long-directory-name")
        .join("another-long-directory")
        .join("report.pdf");
    let events = [ProgressEvent::FileStarted {
        file: 0,
        path: long,
        pages: 2,
    }];
    let shown = screen(&run(&events, options(false, 50), None, false));
    let status = shown.lines().last().unwrap();
    assert!(
        status.contains('…') && status.contains("report.pdf") && status.contains("0/2 pages"),
        "{status:?}"
    );
    assert!(console::measure_text_width(status) < 50);
}

#[test]
fn colour_only_when_enabled() {
    assert!(has_color(&run(
        &scripted_run(),
        options(true, 100),
        None,
        true
    )));
    assert!(!has_color(&run(
        &scripted_run(),
        options(false, 100),
        None,
        true
    )));
}

#[test]
fn ticks_animate_the_spinner() {
    let events = &scripted_run()[..3];
    let a = screen(&run(events, options(false, 100), None, false));
    let mut out = Vec::new();
    {
        let mut renderer =
            RichRenderer::new(&mut out, options(false, 100), Box::new(|| Duration::ZERO));
        for e in events {
            renderer.render(e);
        }
        renderer.tick(Duration::from_millis(80));
    }
    let b = screen(&out);
    assert_ne!(
        a.lines().last(),
        b.lines().last(),
        "different spinner frames:\n{a}\n---\n{b}"
    );
}
