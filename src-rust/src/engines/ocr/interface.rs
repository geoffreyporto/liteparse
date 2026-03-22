//! OCR engine trait abstraction.
//!
//! Defines the interface for OCR engines. Phase 3 provides the trait only;
//! concrete implementations (Tesseract, HTTP server) are planned for Phase 4.

use crate::core::errors::CoreResult;

/// OCR recognition options.
#[derive(Debug, Clone)]
pub struct OcrOptions {
    /// Language code(s) for recognition (e.g., "eng", "spa").
    pub language: String,
    /// Whether to auto-detect and correct text rotation.
    pub correct_rotation: bool,
    /// DPI used when rendering the page image.
    pub dpi: u32,
}

impl Default for OcrOptions {
    fn default() -> Self {
        Self {
            language: "eng".to_string(),
            correct_rotation: true,
            dpi: 150,
        }
    }
}

/// Single OCR recognition result with position and confidence.
#[derive(Debug, Clone)]
pub struct OcrResult {
    /// Recognized text.
    pub text: String,
    /// X coordinate in image pixels.
    pub x: f64,
    /// Y coordinate in image pixels.
    pub y: f64,
    /// Width in image pixels.
    pub width: f64,
    /// Height in image pixels.
    pub height: f64,
    /// Recognition confidence (0.0 to 1.0).
    pub confidence: f64,
}

/// Trait for OCR engines.
///
/// Implementations process image data and return recognized text
/// with bounding box positions and confidence scores.
///
/// # AGENTS.md Reference
///
/// This follows Key Design Decision #1: Engine Abstraction Pattern.
/// OCR auto-detection: HTTP OCR if URL provided, otherwise Tesseract.js equivalent.
pub trait OcrEngine: Send + Sync {
    /// Returns the engine name for logging/identification.
    fn name(&self) -> &str;

    /// Recognizes text in an image buffer.
    ///
    /// # Arguments
    /// * `image_data` - Raw image bytes (PNG/JPEG format)
    /// * `options` - Recognition options (language, rotation correction)
    fn recognize(&self, image_data: &[u8], options: &OcrOptions) -> CoreResult<Vec<OcrResult>>;
}
