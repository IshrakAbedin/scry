use std::process::ExitCode;

use scry::cli::parse_from;
use scry::error::ExitStatus;

fn main() -> ExitCode {
    let cli = match parse_from(std::env::args_os()) {
        Ok(cli) => cli,
        // Prints help/version (exit 0) or the usage error (exit 2).
        Err(err) => err.exit(),
    };
    // The run path, `doctor` and `models` arrive in later tasks (T2.7, T2.8, M5).
    let what = match cli.command {
        Some(command) => format!("`{command:?}`").to_lowercase(),
        None => "document parsing".to_owned(),
    };
    eprintln!("scry: {what} is not implemented yet");
    ExitCode::from(ExitStatus::Failure.code())
}
