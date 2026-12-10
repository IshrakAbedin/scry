//! T6.1: terminal facts, mode and colour rules, and the renderer pump (SPEC §5; D-34).

use std::sync::mpsc;
use std::time::Duration;

use scry::cli::ProgressArg;
use scry::events::ProgressEvent;
use scry::ui::{Mode, NARROW_WIDTH, RecordingRenderer, TermInfo, choose_mode, color_enabled, pump};

fn tty(width: Option<u16>) -> TermInfo {
    TermInfo {
        is_tty: true,
        width,
    }
}

fn pipe() -> TermInfo {
    TermInfo {
        is_tty: false,
        width: None,
    }
}

#[test]
fn auto_mode_follows_the_terminal() {
    assert_eq!(
        choose_mode(ProgressArg::Auto, false, &tty(Some(120))),
        Mode::Rich
    );
    assert_eq!(choose_mode(ProgressArg::Auto, false, &pipe()), Mode::Plain);
}

#[test]
fn explicit_modes_win_and_quiet_silences_progress() {
    assert_eq!(choose_mode(ProgressArg::Rich, false, &pipe()), Mode::Rich);
    assert_eq!(
        choose_mode(ProgressArg::Plain, false, &tty(None)),
        Mode::Plain
    );
    assert_eq!(
        choose_mode(ProgressArg::Json, false, &tty(None)),
        Mode::Json
    );
    assert_eq!(
        choose_mode(ProgressArg::Auto, true, &tty(None)),
        Mode::Quiet
    );
    assert_eq!(
        choose_mode(ProgressArg::Rich, true, &tty(None)),
        Mode::Quiet
    );
    assert_eq!(
        choose_mode(ProgressArg::Json, true, &tty(None)),
        Mode::Json,
        "scripts keep their events"
    );
}

#[test]
fn colour_respects_no_color_and_the_flag() {
    assert!(color_enabled(Mode::Rich, false, None));
    assert!(!color_enabled(Mode::Rich, true, None), "--no-color");
    assert!(!color_enabled(Mode::Rich, false, Some("1")), "NO_COLOR=1");
    assert!(
        color_enabled(Mode::Rich, false, Some("")),
        "an empty NO_COLOR is ignored (no-color.org)"
    );
    for mode in [Mode::Plain, Mode::Json, Mode::Quiet] {
        assert!(
            !color_enabled(mode, false, None),
            "{mode:?} never uses ANSI codes"
        );
    }
}

#[test]
fn width_defaults_and_narrow_threshold() {
    assert_eq!(tty(None).columns(), 80);
    assert_eq!(tty(Some(150)).columns(), 150);
    assert_eq!(NARROW_WIDTH, 60);
    assert!(tty(Some(59)).is_narrow());
    assert!(!tty(Some(60)).is_narrow());
}

#[test]
fn pump_delivers_every_event_ticks_while_waiting_and_finishes() {
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        tx.send(ProgressEvent::Note {
            message: "a".into(),
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(60));
        tx.send(ProgressEvent::Note {
            message: "b".into(),
        })
        .unwrap();
    });
    let mut renderer = RecordingRenderer::default();
    pump(&rx, &mut renderer, Some(Duration::from_millis(10)));
    worker.join().unwrap();
    assert_eq!(renderer.events.len(), 2);
    assert!(renderer.finished);
    assert!(renderer.ticks >= 1, "ticks while no event arrives");
}

#[test]
fn pump_without_ticks_just_drains() {
    let (tx, rx) = mpsc::channel();
    tx.send(ProgressEvent::Note {
        message: "a".into(),
    })
    .unwrap();
    drop(tx);
    let mut renderer = RecordingRenderer::default();
    pump(&rx, &mut renderer, None);
    assert_eq!(
        (renderer.events.len(), renderer.ticks, renderer.finished),
        (1, 0, true)
    );
}
