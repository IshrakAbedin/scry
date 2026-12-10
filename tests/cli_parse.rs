//! T2.3: the CLI accepts every SPEC §4 flag and subcommand, and rejects invalid combinations
//! as usage errors (exit code 2).

use std::path::PathBuf;

use assert_cmd::Command;
use predicates::prelude::*;
use scry::cli::{
    Cli, Command as Sub, DeviceArg, FormatArg, ModelsAction, OcrArg, ProgressArg, parse_from,
};

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    parse_from(std::iter::once("scry").chain(args.iter().copied()))
}

fn usage_error(args: &[&str]) -> String {
    let err = parse(args).expect_err("expected a usage error");
    assert_eq!(err.exit_code(), 2, "usage errors exit with 2: {err}");
    err.to_string()
}

#[test]
fn defaults_for_a_single_input() {
    let cli = parse(&["scan.pdf"]).unwrap();
    assert!(cli.command.is_none());
    let run = &cli.run;
    assert_eq!(run.inputs, vec![PathBuf::from("scan.pdf")]);
    assert_eq!(run.output, None);
    assert_eq!(run.format, FormatArg::Md);
    assert_eq!(run.device, None, "None means: env var, then auto (T2.5)");
    assert_eq!(run.pages, None);
    assert_eq!(run.dpi, 200);
    assert_eq!(run.ocr, OcrArg::Auto);
    assert!(!run.recursive && !run.save_figures);
    assert_eq!(run.layout_threshold, None);
    assert_eq!(cli.global.progress, ProgressArg::Auto);
    assert_eq!(cli.global.models_dir, None);
    assert!(!cli.global.no_color && !cli.global.quiet);
    assert_eq!(cli.global.verbose, 0);
}

#[test]
fn every_main_option_parses() {
    let cli = parse(&[
        "-o",
        "out dir",
        "--format",
        "json",
        "--device",
        "gpu",
        "--pages",
        "1-3,7,10-",
        "--dpi",
        "300",
        "--ocr",
        "never",
        "--recursive",
        "--save-figures",
        "--models-dir",
        "my models",
        "--layout-threshold",
        "0.45",
        "--progress",
        "plain",
        "--no-color",
        "-vv",
        "a.png",
        "b dir",
    ])
    .unwrap();
    let run = &cli.run;
    assert_eq!(
        run.inputs,
        vec![PathBuf::from("a.png"), PathBuf::from("b dir")]
    );
    assert_eq!(run.output, Some(PathBuf::from("out dir")));
    assert_eq!(run.format, FormatArg::Json);
    assert_eq!(run.device, Some(DeviceArg::Gpu));
    assert_eq!(run.pages, Some("1-3,7,10-".parse().unwrap()));
    assert_eq!(run.dpi, 300);
    assert_eq!(run.ocr, OcrArg::Never);
    assert!(run.recursive && run.save_figures);
    assert_eq!(run.layout_threshold, Some(0.45));
    assert_eq!(cli.global.models_dir, Some(PathBuf::from("my models")));
    assert_eq!(cli.global.progress, ProgressArg::Plain);
    assert!(cli.global.no_color);
    assert_eq!(cli.global.verbose, 2);
}

#[test]
fn value_enums_accept_every_documented_value() {
    for (v, expected) in [
        ("md", FormatArg::Md),
        ("json", FormatArg::Json),
        ("txt", FormatArg::Txt),
    ] {
        assert_eq!(
            parse(&["--format", v, "x.png"]).unwrap().run.format,
            expected
        );
    }
    for (v, expected) in [
        ("auto", DeviceArg::Auto),
        ("gpu", DeviceArg::Gpu),
        ("cpu", DeviceArg::Cpu),
    ] {
        assert_eq!(
            parse(&["--device", v, "x.png"]).unwrap().run.device,
            Some(expected)
        );
    }
    for (v, expected) in [
        ("auto", OcrArg::Auto),
        ("always", OcrArg::Always),
        ("never", OcrArg::Never),
    ] {
        assert_eq!(parse(&["--ocr", v, "x.png"]).unwrap().run.ocr, expected);
    }
    for (v, expected) in [
        ("auto", ProgressArg::Auto),
        ("rich", ProgressArg::Rich),
        ("plain", ProgressArg::Plain),
        ("json", ProgressArg::Json),
    ] {
        assert_eq!(
            parse(&["--progress", v, "x.png"]).unwrap().global.progress,
            expected
        );
    }
}

#[test]
fn subcommands_parse_without_inputs() {
    assert!(matches!(
        parse(&["doctor"]).unwrap().command,
        Some(Sub::Doctor)
    ));
    for (args, action) in [
        (&["models"][..], ModelsAction::List),
        (&["models", "list"][..], ModelsAction::List),
        (&["models", "verify"][..], ModelsAction::Verify),
        (&["models", "where"][..], ModelsAction::Where),
    ] {
        match parse(args).unwrap().command {
            Some(Sub::Models { action: got }) => assert_eq!(got, action, "{args:?}"),
            other => panic!("{args:?} parsed as {other:?}"),
        }
    }
    let cli = parse(&["--models-dir", "m", "models", "verify"]).unwrap();
    assert_eq!(cli.global.models_dir, Some(PathBuf::from("m")));
}

#[test]
fn invalid_combinations_are_usage_errors() {
    assert!(usage_error(&[]).contains("<INPUT>"));
    usage_error(&["--format", "pdf", "x.png"]);
    usage_error(&["--device", "tpu", "x.png"]);
    usage_error(&["-q", "-v", "x.png"]);
    usage_error(&["doctor", "x.png"]);
    assert!(usage_error(&["--dpi", "10", "x.png"]).contains("--dpi"));
    assert!(usage_error(&["--dpi", "5000", "x.png"]).contains("--dpi"));
    assert!(usage_error(&["--layout-threshold", "1.5", "x.png"]).contains("--layout-threshold"));
    assert!(usage_error(&["--layout-threshold", "-0.1", "x.png"]).contains("--layout-threshold"));
    let msg = usage_error(&["a.png", "b.png"]);
    assert!(
        msg.contains("--output"),
        "several inputs need an output directory: {msg}"
    );
    let msg = usage_error(&["--save-figures", "a.png"]);
    assert!(
        msg.contains("--output"),
        "saved figures need an output directory: {msg}"
    );
}

#[test]
fn help_lists_every_option_and_subcommand() {
    let mut assert = Command::cargo_bin("scry")
        .unwrap()
        .arg("--help")
        .assert()
        .success();
    for needle in [
        "--output",
        "--format",
        "--device",
        "--pages",
        "--dpi",
        "--ocr",
        "--recursive",
        "--save-figures",
        "--models-dir",
        "--layout-threshold",
        "--progress",
        "--no-color",
        "--quiet",
        "--verbose",
        "--version",
        "doctor",
        "models",
    ] {
        assert = assert.stdout(predicate::str::contains(needle));
    }
}

#[test]
fn binary_rejects_invalid_combination_with_exit_2() {
    Command::cargo_bin("scry")
        .unwrap()
        .args(["a.png", "b.png"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--output"));
}
