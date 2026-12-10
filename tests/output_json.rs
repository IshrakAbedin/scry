//! T5.5: the JSON writer and its documented, versioned schema (SPEC §2.4; D-30).

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::repo_path;
use scry::device::Device;
use scry::document::{BBox, Content, Document, Page, Region, RegionClass, Source};
use scry::models::Manifest;
use scry::output::json::{RunMetadata, SCHEMA_VERSION, render};
use serde_json::Value;

fn document() -> Document {
    let regions = vec![
        Region {
            id: 1,
            class: RegionClass::DocTitle,
            bbox: BBox::new(76.65, 73.9, 674.2, 110.66),
            polygon: None,
            score: 0.8296,
            order: 1,
            source: Source::Ocr,
            content: Content::Text {
                text: "Annual Report".into(),
            },
        },
        Region {
            id: 2,
            class: RegionClass::Table,
            bbox: BBox::new(78.0, 525.5, 761.6, 709.7),
            polygon: None,
            score: 0.9886,
            order: 2,
            source: Source::Ocr,
            content: Content::Table {
                html: "<table><tr><td>Q1</td></tr></table>".into(),
            },
        },
        Region {
            id: 3,
            class: RegionClass::Image,
            bbox: BBox::new(10.0, 800.0, 300.0, 1000.0),
            polygon: None,
            score: 0.71,
            order: 3,
            source: Source::Ocr,
            content: Content::Figure { path: None },
        },
    ];
    Document {
        input: PathBuf::from("docs").join("report.pdf"),
        pages: vec![Page {
            number: 1,
            width: 1700,
            height: 2200,
            regions,
        }],
    }
}

fn metadata() -> RunMetadata {
    RunMetadata {
        scry_version: "0.0.0-test".into(),
        models: RunMetadata::models_from(&Manifest::builtin()),
        layout_device: Device::Cpu,
        recognize_device: Device::Cuda { ordinal: 0 },
        elapsed: Duration::from_millis(12_345),
    }
}

#[test]
fn json_snapshot() {
    insta::assert_snapshot!("json_document", render(&document(), &metadata()));
}

#[test]
fn output_is_valid_json_with_one_trailing_newline_and_round_trips() {
    let out = render(&document(), &metadata());
    assert!(out.ends_with("}\n") && !out.ends_with("\n\n"));
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["schema_version"], SCHEMA_VERSION);
    assert_eq!(
        value["input"], "docs/report.pdf",
        "paths use / on every platform"
    );
    let pages: Vec<Page> = serde_json::from_value(value["pages"].clone()).unwrap();
    assert_eq!(pages, document().pages);
}

#[test]
fn run_metadata_names_models_devices_and_time() {
    let value: Value = serde_json::from_str(&render(&document(), &metadata())).unwrap();
    let run = &value["run"];
    assert_eq!(run["scry_version"], "0.0.0-test");
    assert_eq!(run["devices"]["layout"], "cpu");
    assert_eq!(run["devices"]["recognize"], "cuda:0");
    assert_eq!(run["elapsed_ms"], 12_345);
    let names: Vec<&str> = run["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["paddleocr-vl-1.8", "pp-doclayoutv4"]);
    assert_eq!(run["models"][0]["revision"].as_str().unwrap().len(), 40);
}

#[test]
fn schema_document_describes_every_key() {
    let doc = std::fs::read_to_string(repo_path(&["docs", "output-schema.md"])).unwrap();
    assert!(
        doc.contains(&format!("`schema_version`: {SCHEMA_VERSION}")),
        "states the current version"
    );
    let value: Value = serde_json::from_str(&render(&document(), &metadata())).unwrap();
    let mut keys = Vec::new();
    collect_keys(&value, &mut keys);
    for key in keys {
        assert!(
            doc.contains(&format!("`{key}`")),
            "docs/output-schema.md does not mention `{key}`"
        );
    }
}

fn collect_keys(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                keys.push(k.clone());
                collect_keys(v, keys);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_keys(v, keys)),
        _ => {}
    }
}
