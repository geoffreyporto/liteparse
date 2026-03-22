//! PDF parsing engines.
//!
//! Provides pluggable PDF backends for document parsing and text extraction.
//! Implementations follow the Engine Abstraction Pattern from AGENTS.md.

pub mod interface;
pub mod lopdf;
pub mod pdfium;

pub use interface::{PdfDocument, PdfEngine, PdfInput};
pub use lopdf::LopdfEngine;
pub use pdfium::PdfiumEngine;
