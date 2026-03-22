//! Text extraction and spatial analysis pipeline.
//!
//! This module contains the core processing algorithms ported from TypeScript:
//! - Grid projection (spatial text layout reconstruction)
//! - Bounding box construction and OCR integration
//! - Text cleanup and post-processing
//! - OCR utilities and coordinate conversion
//! - Unicode text transformations
//! - Markup tag application

pub mod bbox;
pub mod clean_text;
pub mod grid_projection;
pub mod markup_utils;
pub mod ocr_processor;
pub mod ocr_region_detection;
pub mod ocr_utils;
pub mod text_utils;
pub mod traits;

pub use bbox::BboxBuilderImpl;
pub use clean_text::TextCleanerImpl;
pub use grid_projection::GridProjectorImpl;
pub use markup_utils::MarkupTaggerImpl;
pub use ocr_processor::{merge_ocr_with_native, process_page_ocr, OcrProcessorConfig};
pub use ocr_region_detection::{detect_ocr_regions, OcrRegion};
pub use ocr_utils::OcrProcessorImpl;
pub use text_utils::TextTransformerImpl;
