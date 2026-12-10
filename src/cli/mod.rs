//! Command-line definitions (clap derive) and argument validation (SPEC §4).
//!
//! Env-var fallbacks (`SCRY_DEVICE`, `SCRY_MODELS_DIR`) are not handled here. The flags stay
//! `Option`s and the device selection (T2.5) and model locator (T2.7) resolve
//! flag → env → default as pure functions.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

use crate::ingest::pages::PageRanges;

pub mod models_cmd;
pub mod run;

/// Local, offline document OCR for images and PDFs.
#[derive(Debug, Parser)]
#[command(
    name = "scry",
    bin_name = "scry",
    version,
    about,
    subcommand_negates_reqs = true,
    override_usage = "scry [OPTIONS] <INPUT>...\n       scry [OPTIONS] <COMMAND>"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[command(flatten)]
    pub run: RunArgs,
    #[command(flatten)]
    pub global: GlobalArgs,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Report devices, native libraries and model files.
    Doctor,
    /// Show, verify or locate the model files.
    Models {
        #[arg(value_enum, default_value_t = ModelsAction::List)]
        action: ModelsAction,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ModelsAction {
    /// List expected model files and whether they are present.
    List,
    /// Check every model file's size and sha256.
    Verify,
    /// Print where each model must go and where to download it.
    Where,
}

/// Options of the main command (parse documents).
#[derive(Debug, Clone, Args)]
pub struct RunArgs {
    /// Images, PDFs or directories to parse.
    #[arg(value_name = "INPUT", required = true)]
    pub inputs: Vec<PathBuf>,
    /// Write `<DIR>/<input stem>.<ext>` instead of printing to stdout.
    #[arg(short, long, value_name = "DIR")]
    pub output: Option<PathBuf>,
    /// Output format.
    #[arg(long, value_enum, default_value_t = FormatArg::Md)]
    pub format: FormatArg,
    /// Where to run the models [default: $SCRY_DEVICE, else auto].
    #[arg(long, value_enum)]
    pub device: Option<DeviceArg>,
    /// Pages to parse, 1-based: e.g. `1-3,7,10-`.
    #[arg(long, value_name = "RANGES")]
    pub pages: Option<PageRanges>,
    /// Resolution for rendering PDF pages.
    #[arg(long, value_name = "N", default_value_t = 200,
          value_parser = clap::value_parser!(u32).range(MIN_DPI..=MAX_DPI))]
    pub dpi: u32,
    /// OCR for PDF pages that have a text layer: auto (only if the text layer is unusable),
    /// always, or never.
    #[arg(long, value_enum, default_value_t = OcrArg::Auto)]
    pub ocr: OcrArg,
    /// Search directories recursively.
    #[arg(long)]
    pub recursive: bool,
    /// Save figure crops next to the output (needs --output).
    #[arg(long)]
    pub save_figures: bool,
    /// Layout score threshold in 0..=1 [default: the model's, 0.3].
    #[arg(long, value_name = "F", value_parser = parse_threshold, allow_negative_numbers = true)]
    pub layout_threshold: Option<f32>,
}

/// Options shared by every command.
#[derive(Debug, Clone, Args)]
pub struct GlobalArgs {
    /// Model directory [default: $SCRY_MODELS_DIR, else ./models next to the binary].
    #[arg(long, value_name = "DIR", global = true)]
    pub models_dir: Option<PathBuf>,
    /// Progress display on stderr.
    #[arg(long, value_enum, default_value_t = ProgressArg::Auto, global = true)]
    pub progress: ProgressArg,
    /// Disable colours (also honours NO_COLOR).
    #[arg(long, global = true)]
    pub no_color: bool,
    /// Only print errors.
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
    /// More diagnostics on stderr (-v, -vv).
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    Md,
    Json,
    Txt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DeviceArg {
    Auto,
    Gpu,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OcrArg {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ProgressArg {
    Auto,
    Rich,
    Plain,
    Json,
}

/// Accepted `--dpi` range: below 50 text is unreadable; above 1200 pages get huge.
pub const MIN_DPI: i64 = 50;
pub const MAX_DPI: i64 = 1200;

fn parse_threshold(value: &str) -> Result<f32, String> {
    let threshold: f32 = value
        .parse()
        .map_err(|_| format!("`{value}` is not a number"))?;
    if (0.0..=1.0).contains(&threshold) {
        Ok(threshold)
    } else {
        Err(format!("{threshold} is not in 0..=1"))
    }
}

/// Parse and validate arguments. Errors are clap errors: usage problems exit with 2, and
/// `--help`/`--version` are "errors" that print and exit with 0.
pub fn parse_from<I, T>(args: I) -> Result<Cli, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = Cli::try_parse_from(args)?;
    cli.validate()?;
    Ok(cli)
}

impl Cli {
    /// Checks that clap's declarative rules cannot express.
    fn validate(&self) -> Result<(), clap::Error> {
        if self.command.is_some() {
            return Ok(());
        }
        let run = &self.run;
        if run.output.is_none() {
            if run.inputs.len() > 1 {
                return Err(usage(
                    "several inputs need an output directory: add --output <DIR>",
                ));
            }
            if run.save_figures {
                return Err(usage(
                    "--save-figures needs an output directory: add --output <DIR>",
                ));
            }
        }
        Ok(())
    }
}

fn usage(message: &str) -> clap::Error {
    Cli::command().error(ErrorKind::ArgumentConflict, message)
}

impl From<OcrArg> for crate::ingest::text_layer::OcrMode {
    fn from(arg: OcrArg) -> Self {
        match arg {
            OcrArg::Auto => Self::Auto,
            OcrArg::Always => Self::Always,
            OcrArg::Never => Self::Never,
        }
    }
}
