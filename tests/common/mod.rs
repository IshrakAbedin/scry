//! Helpers shared by integration tests (`mod common;`).
#![allow(dead_code)]

use std::path::PathBuf;

pub fn repo_path(parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from(env!("CARGO_MANIFEST_DIR")), |p, s| p.join(s))
}

pub fn fixture(name: &str) -> PathBuf {
    repo_path(&["tests", "fixtures", name])
}

pub fn models_dir() -> PathBuf {
    std::env::var_os("SCRY_MODELS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_path(&["models"]))
}

/// Model tests are `#[ignore]`d and also need `SCRY_MODEL_TESTS=1` (AGENTS.md §3).
pub fn model_tests_enabled() -> bool {
    let on = std::env::var("SCRY_MODEL_TESTS").as_deref() == Ok("1");
    if !on {
        eprintln!("skipped: set SCRY_MODEL_TESTS=1");
    }
    on
}

/// Levenshtein distance over Unicode scalar values, divided by the longer length
/// (the SPEC §6 parity measure).
pub fn normalised_edit_distance(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()] as f64 / a.len().max(b.len()) as f64
}

pub mod events;
pub mod screen;
