//! OCR (Optical Character Recognition) engines.
//!
//! Provides pluggable OCR backends for text recognition in images.
//! Implementations follow the Engine Abstraction Pattern from AGENTS.md.
//! Phase 4 will include concrete implementations (Tesseract, HTTP servers).

pub mod interface;

pub use interface::{OcrEngine, OcrOptions, OcrResult};
