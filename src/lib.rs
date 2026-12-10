//! `scry`: local, offline document OCR (PaddleOCR-VL pipeline).
//!
//! The library never prints; only the CLI layer renders output (AGENTS.md §8).

pub mod cli;
pub mod device;
pub mod doctor;
pub mod document;
pub mod error;
pub mod events;
pub mod ingest;
pub mod layout;
pub mod models;
pub mod output;
pub mod pipeline;
pub mod recognize;
pub mod ui;
