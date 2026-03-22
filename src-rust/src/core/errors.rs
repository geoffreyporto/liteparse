//! Core error types for LiteParse Rust module.
//!
//! Following Apollo GraphQL + Sonatype security standards:
//! - thiserror 2.0 for production errors
//! - Descriptive error messages with context
//! - No unwrap() in production code
//!
//! # AGENTS.md Reference
//!
//! Covers all error scenarios in the data flow:
//! Input → Conversion → PDF Loading → OCR → Grid Projection → Output

use thiserror::Error;

/// Main error type for core module operations.
///
/// Each variant maps to a stage in the LiteParse processing pipeline
/// as documented in AGENTS.md "Data Flow" section.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Invalid configuration value.
    ///
    /// Raised during configuration merging (defaults → file → CLI).
    #[error("Invalid configuration: {field} = {value}")]
    InvalidConfig {
        /// Configuration field name.
        field: String,
        /// Invalid value provided.
        value: String,
    },

    /// PDF parsing failed.
    ///
    /// Raised when the PDF engine (PDF.js, PDFium) cannot extract content.
    #[error("PDF parsing failed: {0}")]
    PdfParsing(String),

    /// OCR processing failed.
    ///
    /// Raised when Tesseract.js or HTTP OCR server returns an error.
    #[error("OCR processing failed: {0}")]
    OcrProcessing(String),

    /// File I/O error.
    ///
    /// Raised when reading input files or writing output.
    #[error("File I/O error: {0}")]
    FileIo(#[from] std::io::Error),

    /// JSON serialization/deserialization error.
    ///
    /// Raised when producing JSON output or parsing configuration files.
    #[error("JSON serialization error: {0}")]
    JsonSerialization(#[from] serde_json::Error),

    /// Processing pipeline error.
    ///
    /// Raised during grid projection, bbox construction, or text cleanup.
    #[error("Processing pipeline error: {0}")]
    ProcessingPipeline(String),

    /// Format conversion error.
    ///
    /// Raised when external tools (LibreOffice, ImageMagick) fail to convert
    /// non-PDF formats (DOCX, XLSX, PPTX, images) to PDF.
    #[error("Format conversion failed: {format} - {reason}")]
    FormatConversion {
        /// Source format that failed to convert (e.g., "docx", "xlsx").
        format: String,
        /// Reason for the conversion failure.
        reason: String,
    },

    /// Engine not available.
    ///
    /// Raised when a required engine (PDF or OCR) is not installed or
    /// cannot be initialized.
    #[error("Engine not available: {engine} - {reason}")]
    EngineNotAvailable {
        /// Engine identifier (e.g., "pdfium", "tesseract", "easyocr").
        engine: String,
        /// Reason the engine is unavailable.
        reason: String,
    },

    /// Type validation error (from TypeError).
    ///
    /// Automatic conversion from `TypeError` via `#[from]`, enabling
    /// the `?` operator across domain type boundaries.
    #[error("{0}")]
    Type(#[from] crate::core::types::TypeError),
}

/// Result type alias for core operations.
pub type CoreResult<T> = Result<T, CoreError>;

// ============= TESTS =============

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::TypeError;

    // --- InvalidConfig ---

    #[test]
    fn test_invalid_config_error() {
        let err = CoreError::InvalidConfig {
            field: "ocr_confidence".to_string(),
            value: "2.0".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("ocr_confidence"));
        assert!(msg.contains("2.0"));
    }

    // --- PdfParsing ---

    #[test]
    fn test_pdf_parsing_error() {
        let err = CoreError::PdfParsing("corrupted file header".to_string());
        assert_eq!(err.to_string(), "PDF parsing failed: corrupted file header");
    }

    // --- OcrProcessing ---

    #[test]
    fn test_ocr_processing_error() {
        let err = CoreError::OcrProcessing("tesseract timeout".to_string());
        assert_eq!(err.to_string(), "OCR processing failed: tesseract timeout");
    }

    // --- FileIo (From<std::io::Error>) ---

    #[test]
    fn test_file_io_from_std_error() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file.pdf not found");
        let core_err: CoreError = io_err.into();
        assert!(matches!(core_err, CoreError::FileIo(_)));
        assert!(core_err.to_string().contains("file.pdf not found"));
    }

    // --- JsonSerialization (From<serde_json::Error>) ---

    #[test]
    fn test_json_serialization_from_serde_error() {
        let json_result: Result<serde_json::Value, _> = serde_json::from_str("{invalid");
        let serde_err = json_result.unwrap_err();
        let core_err: CoreError = serde_err.into();
        assert!(matches!(core_err, CoreError::JsonSerialization(_)));
    }

    // --- ProcessingPipeline ---

    #[test]
    fn test_processing_pipeline_error() {
        let err = CoreError::ProcessingPipeline("grid projection overflow".to_string());
        assert_eq!(
            err.to_string(),
            "Processing pipeline error: grid projection overflow"
        );
    }

    // --- FormatConversion ---

    #[test]
    fn test_format_conversion_error() {
        let err = CoreError::FormatConversion {
            format: "docx".to_string(),
            reason: "LibreOffice not installed".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("docx"));
        assert!(msg.contains("LibreOffice not installed"));
    }

    // --- EngineNotAvailable ---

    #[test]
    fn test_engine_not_available_error() {
        let err = CoreError::EngineNotAvailable {
            engine: "pdfium".to_string(),
            reason: "shared library not found".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("pdfium"));
        assert!(msg.contains("shared library not found"));
    }

    // --- Type (From<TypeError>) ---

    #[test]
    fn test_type_error_from_type_error() {
        let type_err = TypeError::InvalidBbox("negative width".to_string());
        let core_err: CoreError = type_err.into();
        assert!(matches!(core_err, CoreError::Type(_)));
        assert!(core_err.to_string().contains("negative width"));
    }

    #[test]
    fn test_type_error_question_mark_operator() {
        fn validate_something() -> CoreResult<()> {
            let _bbox = crate::core::types::Bbox::new(10.0, 20.0, -5.0, 30.0)?;
            Ok(())
        }

        let result = validate_something();
        assert!(result.is_err());
        assert!(matches!(result, Err(CoreError::Type(TypeError::InvalidBbox(_)))));
    }

    // --- Debug / Display ---

    #[test]
    fn test_all_variants_are_debug() {
        let errors: Vec<CoreError> = vec![
            CoreError::InvalidConfig {
                field: "f".to_string(),
                value: "v".to_string(),
            },
            CoreError::PdfParsing("test".to_string()),
            CoreError::OcrProcessing("test".to_string()),
            CoreError::ProcessingPipeline("test".to_string()),
            CoreError::FormatConversion {
                format: "xlsx".to_string(),
                reason: "fail".to_string(),
            },
            CoreError::EngineNotAvailable {
                engine: "tesseract".to_string(),
                reason: "missing".to_string(),
            },
            CoreError::Type(TypeError::MissingField("x".to_string())),
        ];

        for err in &errors {
            // Verifica que Debug y Display funcionan sin panic
            let _debug = format!("{:?}", err);
            let _display = format!("{}", err);
        }
        assert_eq!(errors.len(), 7);
    }

    // --- Pattern matching exhaustiveness ---

    #[test]
    fn test_pattern_matching_all_variants() {
        let err = CoreError::PdfParsing("test".to_string());
        let matched = match err {
            CoreError::InvalidConfig { .. } => "config",
            CoreError::PdfParsing(_) => "pdf",
            CoreError::OcrProcessing(_) => "ocr",
            CoreError::FileIo(_) => "io",
            CoreError::JsonSerialization(_) => "json",
            CoreError::ProcessingPipeline(_) => "pipeline",
            CoreError::FormatConversion { .. } => "conversion",
            CoreError::EngineNotAvailable { .. } => "engine",
            CoreError::Type(_) => "type",
        };
        assert_eq!(matched, "pdf");
    }
}
