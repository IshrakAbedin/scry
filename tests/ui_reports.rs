//! T6.6: rich output for `scry models` and the plain/rich choice for stdout reports (D-39).

use scry::cli::{ModelsAction, ProgressArg, models_cmd};
use scry::error::ExitStatus;
use scry::ui::{ReportStyle, TermInfo};

fn models_output(action: ModelsAction, style: ReportStyle) -> (String, ExitStatus) {
    let tmp = tempfile::tempdir().unwrap();
    let mut out = Vec::new();
    let status = models_cmd::run(action, tmp.path(), &mut out, style).unwrap();
    let text = String::from_utf8(out)
        .unwrap()
        .replace(&tmp.path().display().to_string(), "<models>");
    (text, status)
}

const RICH: ReportStyle = ReportStyle {
    rich: true,
    color: false,
};

#[test]
fn rich_models_verify_on_an_empty_dir() {
    let (text, status) = models_output(ModelsAction::Verify, RICH);
    assert_eq!(status, ExitStatus::MissingResources);
    insta::assert_snapshot!("models_rich_verify_missing", text);
}

#[test]
fn plain_models_output_is_unchanged_ascii() {
    let (text, _) = models_output(ModelsAction::List, ReportStyle::PLAIN);
    assert!(text.is_ascii() && text.contains("  missing "), "{text}");
}

#[test]
fn rich_models_colour_only_when_asked() {
    let (text, _) = models_output(
        ModelsAction::List,
        ReportStyle {
            rich: true,
            color: true,
        },
    );
    assert!(text.contains("\u{1b}["));
    let (text, _) = models_output(ModelsAction::List, RICH);
    assert!(!text.contains('\u{1b}'));
}

#[test]
fn report_style_follows_stdout_and_flags() {
    let tty = TermInfo {
        is_tty: true,
        width: Some(100),
    };
    let pipe = TermInfo {
        is_tty: false,
        width: None,
    };
    let choose = ReportStyle::choose;
    assert_eq!(
        choose(ProgressArg::Auto, &tty, false, None),
        ReportStyle {
            rich: true,
            color: true
        }
    );
    assert_eq!(
        choose(ProgressArg::Auto, &pipe, false, None),
        ReportStyle::PLAIN
    );
    assert_eq!(
        choose(ProgressArg::Plain, &tty, false, None),
        ReportStyle::PLAIN
    );
    assert_eq!(
        choose(ProgressArg::Json, &tty, false, None),
        ReportStyle::PLAIN
    );
    assert_eq!(
        choose(ProgressArg::Rich, &pipe, false, None),
        ReportStyle {
            rich: true,
            color: true
        }
    );
    assert_eq!(
        choose(ProgressArg::Auto, &tty, true, None),
        ReportStyle {
            rich: true,
            color: false
        }
    );
    assert_eq!(
        choose(ProgressArg::Auto, &tty, false, Some("1")),
        ReportStyle {
            rich: true,
            color: false
        }
    );
}
