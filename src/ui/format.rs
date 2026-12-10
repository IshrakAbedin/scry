//! Small text helpers shared by the renderers.

use std::path::Path;
use std::time::Duration;

/// `4ms`, `0.4s`, `12.3s`, `1m 01s`, `1h 02m`.
pub fn format_duration(d: Duration) -> String {
    let ms = d.as_millis();
    let secs = d.as_secs();
    if ms < 100 {
        format!("{ms}ms")
    } else if secs < 60 {
        format!("{:.1}s", d.as_secs_f64())
    } else if secs < 3600 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// `1 page`, `2 pages`.
pub fn count(n: impl Into<u64>, singular: &str) -> String {
    let n = n.into();
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {singular}s")
    }
}

/// Paths are shown with `/` on every platform, like the JSON output (D-30), so output is
/// the same everywhere.
pub fn show_path(path: &Path) -> String {
    crate::output::json::portable_path(path)
}
