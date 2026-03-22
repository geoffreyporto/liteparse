//! Pluggable PDF and OCR engine abstractions.
//!
//! This module provides the engine trait definitions and concrete implementations:
//! - `pdf` - PDF parsing engines (interfaces and implementations)
//! - `ocr` - OCR recognition engines (interfaces and implementations)
//!
//! Following the Engine Abstraction Pattern from AGENTS.md, each subsystem
//! defines its interface and concrete implementations independently.

pub mod pdf;
pub mod ocr;

pub use pdf::{LopdfEngine, PdfDocument, PdfEngine, PdfInput, PdfiumEngine};
pub use ocr::{OcrEngine, OcrOptions, OcrResult, TesseractEngine};
