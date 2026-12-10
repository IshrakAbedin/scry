//! A scripted event sequence for renderer snapshots: two inputs, the first a 2-page PDF
//! (one OCR page, one native page) written to a file, the second a failure with a hint.
#![allow(dead_code)]

use std::path::PathBuf;
use std::time::Duration;

use scry::device::Device;
use scry::events::{FileOutcome, ProgressEvent, Step};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub fn scripted_run() -> Vec<ProgressEvent> {
    use ProgressEvent::*;
    let pdf = PathBuf::from("docs").join("report.pdf");
    let mut events = vec![
        RunStarted {
            inputs: 2,
            layout_device: Device::Cpu,
            recognize_device: Device::Cpu,
        },
        Note {
            message: "NVIDIA GeForce GTX 1060 has compute capability 6.1; scry needs 8.0 or newer"
                .into(),
        },
        FileStarted {
            file: 0,
            path: pdf,
            pages: 2,
        },
        StepStarted {
            file: 0,
            page: 1,
            step: Step::TextLayer,
        },
        StepFinished {
            file: 0,
            page: 1,
            step: Step::TextLayer,
            elapsed: ms(12),
        },
        StepStarted {
            file: 0,
            page: 1,
            step: Step::Render,
        },
        StepFinished {
            file: 0,
            page: 1,
            step: Step::Render,
            elapsed: ms(420),
        },
        StepStarted {
            file: 0,
            page: 1,
            step: Step::Layout,
        },
        StepFinished {
            file: 0,
            page: 1,
            step: Step::Layout,
            elapsed: ms(2700),
        },
        LayoutFound {
            file: 0,
            page: 1,
            regions: 3,
        },
        StepStarted {
            file: 0,
            page: 1,
            step: Step::Recognize,
        },
    ];
    for done in 1..=2 {
        events.push(RegionRecognized {
            file: 0,
            page: 1,
            done,
            total: 2,
        });
    }
    events.extend([
        StepFinished {
            file: 0,
            page: 1,
            step: Step::Recognize,
            elapsed: ms(61_250),
        },
        StepStarted {
            file: 0,
            page: 1,
            step: Step::Assemble,
        },
        StepFinished {
            file: 0,
            page: 1,
            step: Step::Assemble,
            elapsed: ms(1),
        },
        StepStarted {
            file: 0,
            page: 2,
            step: Step::TextLayer,
        },
        StepFinished {
            file: 0,
            page: 2,
            step: Step::TextLayer,
            elapsed: ms(8),
        },
        StepStarted {
            file: 0,
            page: 2,
            step: Step::Assemble,
        },
        StepFinished {
            file: 0,
            page: 2,
            step: Step::Assemble,
            elapsed: ms(3),
        },
        FileFinished {
            file: 0,
            outcome: FileOutcome::Done {
                output: Some(PathBuf::from("out").join("report.md")),
                pages: 2,
                regions: 4,
            },
            elapsed: ms(64_400),
        },
        FileFinished {
            file: 1,
            outcome: FileOutcome::Failed {
                message: "scans/broken.png: could not decode the image: invalid PNG signature"
                    .into(),
                hint: Some("Check that the file opens in an image viewer.".into()),
            },
            elapsed: ms(2),
        },
        RunFinished {
            succeeded: 1,
            failed: 1,
            elapsed: ms(64_450),
        },
    ]);
    events
}
