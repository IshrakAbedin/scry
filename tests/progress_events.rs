//! T2.6: progress events flow from the core (through a sink/channel) to a renderer.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use scry::device::Device;
use scry::events::{FileOutcome, ProgressEvent, ProgressSink, Step};
use scry::ui::{NoopRenderer, RecordingRenderer, Renderer, pump};

fn scripted_run() -> Vec<ProgressEvent> {
    vec![
        ProgressEvent::RunStarted {
            inputs: 1,
            layout_device: Device::Cpu,
            recognize_device: Device::Cpu,
        },
        ProgressEvent::Note {
            message: "using CPU: no CUDA GPU found".into(),
        },
        ProgressEvent::FileStarted {
            file: 0,
            path: PathBuf::from("dir with space").join("scan.pdf"),
            pages: 2,
        },
        ProgressEvent::StepStarted {
            file: 0,
            page: 1,
            step: Step::Render,
        },
        ProgressEvent::StepFinished {
            file: 0,
            page: 1,
            step: Step::Render,
            elapsed: Duration::from_millis(120),
        },
        ProgressEvent::LayoutFound {
            file: 0,
            page: 1,
            regions: 14,
        },
        ProgressEvent::RegionRecognized {
            file: 0,
            page: 1,
            done: 1,
            total: 14,
        },
        ProgressEvent::FileFinished {
            file: 0,
            outcome: FileOutcome::Failed {
                message: "page 2: corrupt stream".into(),
                hint: None,
            },
            elapsed: Duration::from_secs(3),
        },
        ProgressEvent::RunFinished {
            succeeded: 0,
            failed: 1,
            elapsed: Duration::from_secs(3),
        },
    ]
}

#[test]
fn channel_delivers_events_in_order_to_the_renderer() {
    let (tx, rx) = mpsc::channel();
    let events = scripted_run();
    let producer = {
        let events = events.clone();
        thread::spawn(move || {
            for event in events {
                tx.emit(event);
            }
            // Dropping the sender ends the pump.
        })
    };
    let mut recorder = RecordingRenderer::default();
    pump(&rx, &mut recorder, None);
    producer.join().unwrap();
    assert_eq!(recorder.events, events);
    assert!(
        recorder.finished,
        "pump calls finish() once the channel closes"
    );
}

#[test]
fn recording_renderer_records_events_directly() {
    // Renderer tests can feed a recorder directly, with no channel or thread.
    let mut recorder = RecordingRenderer::default();
    for event in scripted_run() {
        recorder.render(&event);
    }
    assert_eq!(recorder.events, scripted_run());
}

#[test]
fn noop_renderer_accepts_everything() {
    let mut noop = NoopRenderer;
    for event in scripted_run() {
        noop.render(&event);
    }
    noop.finish();
}

#[test]
fn a_dropped_receiver_does_not_make_emit_panic() {
    let (tx, rx) = mpsc::channel::<ProgressEvent>();
    drop(rx);
    tx.emit(ProgressEvent::Note {
        message: "nobody is listening".into(),
    });
}

#[test]
fn sinks_are_shareable_across_threads() {
    fn assert_sink<S: ProgressSink + Send + Sync>() {}
    assert_sink::<mpsc::Sender<ProgressEvent>>();
}
