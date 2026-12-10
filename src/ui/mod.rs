//! Rendering progress events (SPEC §5). Rich, plain and JSON-lines renderers arrive in M6.

use std::sync::mpsc;

pub mod doctor;

use crate::events::ProgressEvent;

/// Turns progress events into output (on stderr, for the real renderers).
pub trait Renderer {
    fn render(&mut self, event: &ProgressEvent);
    /// Called once after the last event (flush, final summary, restore the cursor).
    fn finish(&mut self) {}
}

/// Feed every event from `events` to `renderer` until all senders are dropped, then finish.
pub fn pump(events: &mpsc::Receiver<ProgressEvent>, renderer: &mut dyn Renderer) {
    for event in events.iter() {
        renderer.render(&event);
    }
    renderer.finish();
}

/// Renders nothing (`--quiet`, and tests that do not care).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopRenderer;

impl Renderer for NoopRenderer {
    fn render(&mut self, _event: &ProgressEvent) {}
}

/// Keeps every event, for tests.
#[derive(Debug, Default, Clone)]
pub struct RecordingRenderer {
    pub events: Vec<ProgressEvent>,
    pub finished: bool,
}

impl Renderer for RecordingRenderer {
    fn render(&mut self, event: &ProgressEvent) {
        self.events.push(event.clone());
    }

    fn finish(&mut self) {
        self.finished = true;
    }
}
