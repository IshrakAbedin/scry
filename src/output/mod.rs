//! Output writers (SPEC §2.4): Markdown, JSON and plain text, and where their files go.
//! Text output uses `\n` line endings on every platform (AGENTS.md §8a).

pub mod json;
pub mod markdown;
pub mod text;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::pipeline::FigureTarget;

/// An output format (`--format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Json,
    Text,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Markdown => "md",
            Format::Json => "json",
            Format::Text => "txt",
        }
    }
}

/// Where one input's output goes inside the output directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOutput {
    pub document: PathBuf,
    pub figures: FigureTarget,
}

/// Names output files `<out_dir>/<stem>.<ext>`, adding `-2`, `-3`… when two inputs share a
/// stem (compared case-insensitively, as on Windows and macOS file systems). Deterministic:
/// inputs are planned in batch order.
#[derive(Debug)]
pub struct OutputNames {
    out_dir: PathBuf,
    format: Format,
    used: HashSet<String>,
}

impl OutputNames {
    pub fn new(out_dir: &Path, format: Format) -> Self {
        Self {
            out_dir: out_dir.to_path_buf(),
            format,
            used: HashSet::new(),
        }
    }

    pub fn plan(&mut self, input: &Path) -> PlannedOutput {
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "output".to_owned());
        let mut name = stem.clone();
        let mut n = 1;
        while !self.used.insert(name.to_lowercase()) {
            n += 1;
            name = format!("{stem}-{n}");
        }
        let figures = format!("{name}_figures");
        PlannedOutput {
            document: self
                .out_dir
                .join(format!("{name}.{}", self.format.extension())),
            figures: FigureTarget {
                dir: self.out_dir.join(&figures),
                link: figures,
            },
        }
    }
}
