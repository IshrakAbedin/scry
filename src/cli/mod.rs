//! Command-line definitions (clap derive).

use clap::Parser;

/// Local, offline document OCR for images and PDFs.
#[derive(Debug, Parser)]
#[command(name = "scry", version, about)]
pub struct Cli {}
