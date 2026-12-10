//! T8.2: the README documents every command-line option and exit code.

mod common;

use assert_cmd::Command;

#[test]
fn readme_mentions_every_option_and_exit_code() {
    let readme = std::fs::read_to_string(common::repo_path(&["README.md"])).expect("README.md");
    let help = Command::cargo_bin("scry")
        .unwrap()
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    let options: Vec<&str> = help
        .split_whitespace()
        .filter(|w| w.starts_with("--") && w.len() > 2)
        .map(|w| w.trim_end_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '-')))
        .collect();
    assert!(options.len() > 10, "{options:?}");
    for option in options {
        assert!(
            readme.contains(&format!("`{option}")),
            "README.md does not mention `{option}`"
        );
    }
    for command in ["scry doctor", "scry models where", "scry models verify"] {
        assert!(
            readme.contains(command),
            "README.md does not mention `{command}`"
        );
    }
    for code in 0..=5 {
        assert!(
            readme.contains(&format!("| `{code}` |")),
            "README.md lacks exit code {code}"
        );
    }
}
