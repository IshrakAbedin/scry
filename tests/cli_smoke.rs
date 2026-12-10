//! Smoke tests for the `scry` binary.

use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn version_flag_prints_name_and_version() {
    Command::cargo_bin("scry")
        .expect("binary `scry` is built by cargo")
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with(format!(
            "scry {}",
            env!("CARGO_PKG_VERSION")
        )));
}
