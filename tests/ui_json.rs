//! T6.3: the JSON-lines renderer and its documented schema (SPEC §5; D-36).

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use common::events::scripted_run;
use common::repo_path;
use scry::ui::Renderer;
use scry::ui::json::{EVENTS_SCHEMA_VERSION, JsonRenderer};
use serde_json::Value;

fn lines() -> Vec<Value> {
    let mut out = Vec::new();
    {
        let mut renderer = JsonRenderer::new(&mut out);
        for event in scripted_run() {
            renderer.render(&event);
        }
        renderer.tick(Duration::from_secs(1));
        renderer.finish();
    }
    let text = String::from_utf8(out).unwrap();
    assert!(text.ends_with('\n'));
    text.lines()
        .map(|l| serde_json::from_str(l).expect("each line is one JSON object"))
        .collect()
}

#[test]
fn one_object_per_event_and_nothing_for_ticks() {
    assert_eq!(lines().len(), scripted_run().len());
}

#[test]
fn json_lines_snapshot() {
    let text: Vec<String> = lines()
        .iter()
        .map(|v| serde_json::to_string(v).unwrap())
        .collect();
    insta::assert_snapshot!("json_lines_run", text.join("\n"));
}

#[test]
fn every_line_is_versioned_and_named() {
    for line in lines() {
        assert_eq!(line["v"], EVENTS_SCHEMA_VERSION);
        assert!(line["event"].is_string(), "{line}");
    }
}

#[test]
fn schema_document_lists_every_event_and_key() {
    let doc = std::fs::read_to_string(repo_path(&["docs", "output-schema.md"])).unwrap();
    assert!(
        doc.contains("## Progress events"),
        "has a progress events section"
    );
    let mut names = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for line in lines() {
        names.insert(line["event"].as_str().unwrap().to_owned());
        collect_keys(&line, &mut keys);
    }
    assert_eq!(
        names.len(),
        9,
        "the scripted run covers every event kind: {names:?}"
    );
    for name in names.iter().chain(&keys) {
        assert!(
            doc.contains(&format!("`{name}`")),
            "docs/output-schema.md does not mention `{name}`"
        );
    }
}

fn collect_keys(value: &Value, keys: &mut BTreeSet<String>) {
    if let Value::Object(map) = value {
        for (k, v) in map {
            keys.insert(k.clone());
            collect_keys(v, keys);
        }
    }
}

#[test]
fn run_level_errors_are_json_lines_too() {
    let err = scry::error::Error::GpuUnavailable {
        reason: "this build of scry has no GPU support".into(),
    };
    let line = scry::ui::json::run_error_json(&err);
    assert_eq!(line["v"], EVENTS_SCHEMA_VERSION);
    assert_eq!(line["event"], "error");
    assert_eq!(line["exit_code"], 5);
    assert!(line["message"].as_str().unwrap().contains("no GPU support"));
    assert!(line["hint"].as_str().unwrap().contains("scry doctor"));
    let doc = std::fs::read_to_string(repo_path(&["docs", "output-schema.md"])).unwrap();
    for key in ["`error`", "`exit_code`"] {
        assert!(doc.contains(key), "{key} documented");
    }
}
