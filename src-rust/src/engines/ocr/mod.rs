//! OCR (Optical Character Recognition) engines.
//!
//! Provides pluggable OCR backends for text recognition in images.
//! Implementations follow the Engine Abstraction Pattern from AGENTS.md.

pub mod interface;
pub mod tesseract;

pub use interface::{OcrEngine, OcrOptions, OcrResult};
pub use tesseract::TesseractEngine;
