//! PDF engine trait abstraction.
//!
//! Defines the interface that any PDF parsing engine must implement.
//! This follows the Engine Abstraction Pattern from AGENTS.md, allowing
//! swappable PDF backends (lopdf, PDFium, etc.) without changing pipeline logic.

use crate::core::errors::CoreResult;
use crate::core::types::DocumentMetadata;
use crate::processing::traits::PageData;
use std::path::Path;

/// Input source for PDF parsing.
#[derive(Debug, Clone)]
pub enum PdfInput {
    /// File path to a PDF document.
    FilePath(std::path::PathBuf),
    /// Raw PDF bytes in memory.
    Bytes(Vec<u8>),
}

impl PdfInput {
    /// Creates a PdfInput from a file path string.
    pub fn from_path(path: &str) -> Self {
        Self::FilePath(Path::new(path).to_path_buf())
    }

    /// Creates a PdfInput from raw bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self::Bytes(bytes)
    }
}

/// Trait for PDF document access after loading.
///
/// Represents an open PDF document from which pages and metadata
/// can be extracted. Implementations hold the parsed document state.
pub trait PdfDocument {
    /// Returns the total number of pages in the document.
    fn num_pages(&self) -> usize;

    /// Returns document-level metadata (title, author, etc.).
    fn metadata(&self) -> DocumentMetadata;

    /// Extracts a single page by number (1-indexed).
    fn extract_page(&self, page_num: usize) -> CoreResult<PageData>;

    /// Extracts all pages, respecting max_pages and target_pages constraints.
    ///
    /// # Arguments
    /// * `max_pages` - Maximum number of pages to extract (default: all)
    /// * `target_pages` - Optional page range string (e.g., "1-5,10,15-20")
    fn extract_all_pages(
        &self,
        max_pages: Option<usize>,
        target_pages: Option<&str>,
    ) -> CoreResult<Vec<PageData>>;
}

/// Trait for PDF parsing engines.
///
/// Implementations load PDF documents from files or bytes and return
/// a `PdfDocument` handle for page extraction.
///
/// # AGENTS.md Reference
///
/// This follows Key Design Decision #1: Engine Abstraction Pattern.
/// Both PDF and OCR functionality use interface-based abstraction.
pub trait PdfEngine {
    /// Returns the engine name for logging/identification.
    fn name(&self) -> &str;

    /// Loads a PDF document from the given input source.
    fn load_document(&self, input: &PdfInput) -> CoreResult<Box<dyn PdfDocument>>;
}
