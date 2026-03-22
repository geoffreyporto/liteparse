//! `LiteParse` Rust - High-performance PDF text extraction module.
//!
//! A Rust implementation of the `LiteParse` library, providing
//! fast, lightweight document processing with spatial text extraction.
//! This crate provides the processing pipeline for spatial text extraction
//! from PDF documents, designed as a high-performance drop-in replacement
//! for the TypeScript processing module.
//!
//! # Features
//!
//! - Spatial text extraction with precise bounding boxes
//! - Flexible OCR integration
//! - Multi-format support (via conversion)
//! - High-performance grid projection algorithm
//!
//! # Example
//!
//! ```rust,no_run
//! use liteparse_rust::{LiteParse, ProcessingConfig};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let config = ProcessingConfig::default();
//! let parser = LiteParse::new(config);
//! let result = parser.parse("document.pdf")?;
//! println!("Extracted {} pages", result.pages.len());
//! # Ok(())
//! # }
//! ```
//!
//! # Architecture
//!
//! Following Clean Architecture principles:
//! - Domain Layer: `core::types`, `core::config`
//! - Application Layer: `processing`, `parser`
//! - Infrastructure Layer: `engines`
//! - Presentation Layer: CLI (future)

#![warn(missing_docs)]

pub mod core;
pub mod engines;
pub mod output;
pub mod processing;
pub mod utils;

// Re-export main types for convenience
pub use core::{ConfigBuilder, CoreError, ParsedDocument, ProcessingConfig};

use engines::{LopdfEngine, OcrEngine, PdfEngine, PdfInput, PdfiumEngine, TesseractEngine};
use output::{format_json, format_text};
use processing::traits::{GridProjector, TextCleaner};
use processing::{
    merge_ocr_with_native, process_page_ocr, GridProjectorImpl, OcrProcessorConfig,
    TextCleanerImpl,
};

/// Main parser orchestrator.
///
/// Loads PDF documents via the engine abstraction, extracts pages,
/// runs the processing pipeline, and produces formatted output.
///
/// # Example
///
/// ```rust
/// use liteparse_rust::{LiteParse, ProcessingConfig};
///
/// let config = ProcessingConfig::default();
/// let parser = LiteParse::new(config);
/// ```
pub struct LiteParse {
    config: ProcessingConfig,
    pdf_engine: Box<dyn PdfEngine>,
    ocr_engine: Option<Box<dyn OcrEngine>>,
    ocr_config: OcrProcessorConfig,
}

impl LiteParse {
    fn pdfium_quality_gate() -> f64 {
        std::env::var("LITEPARSE_PDFIUM_QUALITY_GATE")
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .map(|v| v.clamp(0.0, 1.0))
            .unwrap_or(0.55)
    }

    fn disable_pdfium_quality_fallback() -> bool {
        std::env::var("LITEPARSE_DISABLE_PDFIUM_QUALITY_FALLBACK")
            .ok()
            .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
            .unwrap_or(false)
    }

    /// Renders pages via PDFium for OCR processing.
    ///
    /// Re-loads the document to access PDFium pages and renders each to PNG.
    fn render_pages_for_ocr(
        &self,
        input: &PdfInput,
        page_data: &mut [processing::traits::PageData],
    ) -> Result<(), CoreError> {
        use crate::processing::ocr_region_detection::detect_ocr_regions;

        // Check if any pages actually need OCR
        let needs_ocr: Vec<usize> = page_data
            .iter()
            .enumerate()
            .filter(|(_, page)| {
                let regions = detect_ocr_regions(page, self.ocr_config.text_density_threshold);
                !regions.is_empty()
            })
            .map(|(i, _)| i)
            .collect();

        if needs_ocr.is_empty() {
            return Ok(());
        }

        // Re-bind PDFium and load document for rendering
        let pdfium = PdfiumEngine::bind_pdfium_static()?;
        let doc = match input {
            PdfInput::FilePath(path) => pdfium
                .load_pdf_from_file(path, None)
                .map_err(|e| CoreError::PdfParsing(format!("Render load failed: {e}")))?,
            PdfInput::Bytes(bytes) => pdfium
                .load_pdf_from_byte_vec(bytes.clone(), None)
                .map_err(|e| CoreError::PdfParsing(format!("Render load failed: {e}")))?,
        };

        let dpi = self.ocr_config.render_dpi;

        for idx in needs_ocr {
            let page_num = page_data[idx].page_number;
            let page_index = page_num.saturating_sub(1);

            let Ok(page_idx_u16) = u16::try_from(page_index) else {
                continue;
            };

            let Ok(page) = doc.pages().get(page_idx_u16) else {
                continue;
            };

            match PdfiumEngine::render_page_to_png(&page, dpi) {
                Ok((png_data, width_px, height_px)) => {
                    page_data[idx].rendered_image =
                        Some(processing::traits::RenderedPage {
                            png_data,
                            width_px,
                            height_px,
                            dpi,
                        });
                }
                Err(_) => continue, // Skip rendering failures silently
            }
        }

        Ok(())
    }

    fn estimate_extraction_quality(page_data: &[processing::traits::PageData]) -> f64 {
        let mut total_items = 0usize;
        let mut total_chars = 0usize;
        let mut single_char_items = 0usize;

        for page in page_data {
            for item in &page.text_items {
                let len = item.text.trim().chars().count();
                if len == 0 {
                    continue;
                }
                total_items += 1;
                total_chars += len;
                if len == 1 {
                    single_char_items += 1;
                }
            }
        }

        if total_items == 0 {
            return 1.0;
        }

        let avg_chars_per_item = total_chars as f64 / total_items as f64;
        let single_char_ratio = single_char_items as f64 / total_items as f64;

        let density_score = (avg_chars_per_item / 4.0).clamp(0.0, 1.0);
        let fragmentation_score = (1.0 - single_char_ratio).clamp(0.0, 1.0);

        // Weighted score: prioritize avoiding char-level fragmentation.
        (density_score * 0.45) + (fragmentation_score * 0.55)
    }

    /// Creates a new `LiteParse` parser with the given configuration.
    #[must_use]
    pub fn new(config: ProcessingConfig) -> Self {
        let pdf_engine: Box<dyn PdfEngine> = match PdfiumEngine::new() {
            Ok(engine) => Box::new(engine),
            Err(_) => Box::new(LopdfEngine::new()),
        };

        // Auto-detect OCR engine (Tesseract if available)
        let ocr_engine: Option<Box<dyn OcrEngine>> = TesseractEngine::new()
            .ok()
            .map(|e| Box::new(e) as Box<dyn OcrEngine>);

        Self {
            config,
            pdf_engine,
            ocr_engine,
            ocr_config: OcrProcessorConfig::default(),
        }
    }

    /// Creates a new `LiteParse` parser with a custom PDF engine.
    #[must_use]
    pub fn with_engine(config: ProcessingConfig, engine: Box<dyn PdfEngine>) -> Self {
        Self {
            config,
            pdf_engine: engine,
            ocr_engine: None,
            ocr_config: OcrProcessorConfig::default(),
        }
    }

    /// Enables selective OCR with the given configuration.
    ///
    /// OCR will process text-sparse regions (embedded images with text).
    /// Requires a Tesseract installation or custom OCR engine.
    #[must_use]
    pub fn with_ocr(mut self, ocr_config: OcrProcessorConfig) -> Self {
        self.ocr_config = ocr_config;
        self
    }

    /// Sets a custom OCR engine.
    #[must_use]
    pub fn with_ocr_engine(mut self, engine: Box<dyn OcrEngine>) -> Self {
        self.ocr_engine = Some(engine);
        self
    }

    /// Returns the current configuration.
    #[must_use]
    pub fn config(&self) -> &ProcessingConfig {
        &self.config
    }

    /// Returns the name of the PDF engine in use.
    #[must_use]
    pub fn engine_name(&self) -> &str {
        self.pdf_engine.name()
    }

    /// Parses a PDF document from a file path.
    ///
    /// # Arguments
    ///
    /// * `path` - Path to the PDF file
    ///
    /// # Returns
    ///
    /// * `Ok(ParsedDocument)` - Parsed document with all pages
    /// * `Err(CoreError)` - If parsing fails
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use liteparse_rust::{LiteParse, ProcessingConfig};
    ///
    /// let parser = LiteParse::new(ProcessingConfig::default());
    /// let result = parser.parse("document.pdf");
    /// ```
    pub fn parse(&self, path: &str) -> Result<ParsedDocument, CoreError> {
        let input = PdfInput::from_path(path);
        self.parse_input(&input)
    }

    /// Parses a PDF document from raw bytes.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Raw PDF bytes
    pub fn parse_bytes(&self, bytes: Vec<u8>) -> Result<ParsedDocument, CoreError> {
        let input = PdfInput::from_bytes(bytes);
        self.parse_input(&input)
    }

    /// Core parsing logic shared by `parse` and `parse_bytes`.
    fn parse_input(&self, input: &PdfInput) -> Result<ParsedDocument, CoreError> {
        let start = std::time::Instant::now();

        // Step 1: Load PDF document via engine
        let doc = self.pdf_engine.load_document(input)?;
        let parse_time = start.elapsed();

        // Step 2: Extract metadata
        let metadata = doc.metadata();

        // Step 3: Extract pages
        let target_pages = self.config.target_pages.as_deref();
        let max_pages = if self.config.max_pages == 0 {
            None
        } else {
            Some(self.config.max_pages)
        };
        let mut page_data = doc.extract_all_pages(max_pages, target_pages)?;

        // Temporary safety net while PDFium run normalization matures:
        // if extraction quality is still too fragmented, fall back to lopdf.
        if self.pdf_engine.name() == "pdfium" && !Self::disable_pdfium_quality_fallback() {
            let quality_score = Self::estimate_extraction_quality(&page_data);
            let quality_gate = Self::pdfium_quality_gate();
            if quality_score < quality_gate {
                let fallback_engine = LopdfEngine::new();
                let fallback_doc = fallback_engine.load_document(input)?;
                page_data = fallback_doc.extract_all_pages(max_pages, target_pages)?;
            }
        }

        // Step 3b: Selective OCR on text-sparse regions
        if self.ocr_config.enabled {
            if let Some(ocr_engine) = &self.ocr_engine {
                // Render pages that need OCR (only via PDFium engine)
                if self.pdf_engine.name() == "pdfium" {
                    self.render_pages_for_ocr(input, &mut page_data)?;
                }

                for page in &mut page_data {
                    let ocr_items =
                        process_page_ocr(page, ocr_engine.as_ref(), &self.ocr_config)?;
                    if !ocr_items.is_empty() {
                        let native = std::mem::take(&mut page.text_items);
                        page.text_items = merge_ocr_with_native(native, ocr_items);
                    }
                }
            }
        }

        let projection_start = std::time::Instant::now();

        // Step 4: Run spatial processing pipeline
        let mut total_text_items = 0;
        for pd in &page_data {
            total_text_items += pd.text_items.len();
        }

        let projector = GridProjectorImpl::new();
        let mut pages = projector
            .project_pages_to_grid(&page_data, &self.config)
            .map_err(|e| CoreError::ProcessingPipeline(e.to_string()))?;

        let cleaner = TextCleanerImpl::new();
        cleaner
            .clean_raw_text(&mut pages, &self.config)
            .map_err(|e| CoreError::ProcessingPipeline(e.to_string()))?;

        let projection_time = projection_start.elapsed();
        let total_time = start.elapsed();

        // Step 5: Build output document
        let stats = core::types::ProcessingStats {
            total_time_ms: total_time.as_secs_f64() * 1000.0,
            parse_time_ms: parse_time.as_secs_f64() * 1000.0,
            projection_time_ms: projection_time.as_secs_f64() * 1000.0,
            text_items_count: total_text_items,
            ..core::types::ProcessingStats::default()
        };

        Ok(ParsedDocument {
            metadata,
            pages,
            config: self.config.clone(),
            stats,
        })
    }

    /// Parses and formats output as JSON.
    pub fn parse_to_json(&self, path: &str) -> Result<String, CoreError> {
        let doc = self.parse(path)?;
        format_json(&doc)
    }

    /// Parses and formats output as plain text.
    pub fn parse_to_text(&self, path: &str) -> Result<String, CoreError> {
        let doc = self.parse(path)?;
        Ok(format_text(&doc))
    }
}

/// Library version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
