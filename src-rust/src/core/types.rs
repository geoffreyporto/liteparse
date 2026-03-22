//! Core type definitions for LiteParse Rust module.
//!
//! This module contains all domain types used throughout the processing pipeline.
//! Types are designed to be compatible with the TypeScript version output format
//! to ensure drop-in replacement capability.
//!
//! # Architecture
//!
//! Following Clean Architecture principles, these types belong to the Domain Layer
//! and should not depend on infrastructure concerns.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ============= ERROR TYPES (thiserror for production safety) =============

/// Errors that can occur during type conversion/validation.
#[derive(Debug, thiserror::Error)]
pub enum TypeError {
    /// Invalid bounding box dimensions or coordinates.
    #[error("Invalid bounding box: {0}")]
    InvalidBbox(String),

    /// Invalid coordinate value (e.g., unsupported rotation angle).
    #[error("Invalid coordinate value: {0}")]
    InvalidCoordinate(String),

    /// A required field is missing during construction.
    #[error("Missing required field: {0}")]
    MissingField(String),

    /// Type conversion between domain types failed.
    #[error("Type conversion failed: {0}")]
    ConversionFailed(String),
}

/// Result type alias for type operations.
pub type TypeResult<T> = Result<T, TypeError>;

// ============= SPATIAL TYPES (Bounding Boxes & Coordinates) =============

/// Represents a 2D bounding box with position and dimensions.
///
/// All coordinates are in PDF points (1/72 inch).
/// Origin is at bottom-left corner of the page (PDF standard).
///
/// # Example
///
/// ```rust
/// use liteparse_rust::core::types::Bbox;
/// let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
/// assert_eq!(bbox.x, 10.0);
/// assert_eq!(bbox.width, 100.0);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bbox {
    /// X coordinate of top-left corner (points)
    pub x: f64,
    /// Y coordinate of top-left corner (points)
    pub y: f64,
    /// Width of the bounding box (points)
    pub width: f64,
    /// Height of the bounding box (points)
    pub height: f64,
}

impl Bbox {
    /// Creates a new bounding box with validation.
    ///
    /// # Arguments
    ///
    /// * `x` - X coordinate of top-left corner
    /// * `y` - Y coordinate of top-left corner
    /// * `width` - Width (must be non-negative)
    /// * `height` - Height (must be non-negative)
    ///
    /// # Errors
    ///
    /// Returns `TypeError::InvalidBbox` if width or height is negative.
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> TypeResult<Self> {
        if width < 0.0 {
            return Err(TypeError::InvalidBbox(format!(
                "Width cannot be negative: {}",
                width
            )));
        }
        if height < 0.0 {
            return Err(TypeError::InvalidBbox(format!(
                "Height cannot be negative: {}",
                height
            )));
        }

        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Returns the right edge X coordinate.
    #[inline]
    pub fn x2(&self) -> f64 {
        self.x + self.width
    }

    /// Returns the bottom edge Y coordinate.
    #[inline]
    pub fn y2(&self) -> f64 {
        self.y + self.height
    }

    /// Returns the center point of the bounding box.
    #[inline]
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Checks if this bbox overlaps with another.
    ///
    /// # AGENTS.md Reference
    ///
    /// Used in OCR merging to detect overlapping text regions (50% threshold).
    pub fn overlaps(&self, other: &Bbox) -> bool {
        !(self.x2() < other.x || other.x2() < self.x || self.y2() < other.y || other.y2() < self.y)
    }

    /// Calculates the overlap area ratio between two bboxes.
    ///
    /// Returns a value between 0.0 (no overlap) and 1.0 (complete overlap).
    pub fn overlap_ratio(&self, other: &Bbox) -> f64 {
        if !self.overlaps(other) {
            return 0.0;
        }

        let intersection_x1 = self.x.max(other.x);
        let intersection_y1 = self.y.max(other.y);
        let intersection_x2 = self.x2().min(other.x2());
        let intersection_y2 = self.y2().min(other.y2());

        let intersection_area =
            (intersection_x2 - intersection_x1) * (intersection_y2 - intersection_y1);
        let union_area = self.area() + other.area() - intersection_area;

        if union_area == 0.0 {
            return 0.0;
        }

        intersection_area / union_area
    }

    /// Returns the area of the bounding box.
    #[inline]
    pub fn area(&self) -> f64 {
        self.width * self.height
    }

    /// Merges two bboxes into one that encompasses both.
    pub fn merge(&self, other: &Bbox) -> Self {
        let x1 = self.x.min(other.x);
        let y1 = self.y.min(other.y);
        let x2 = self.x2().max(other.x2());
        let y2 = self.y2().max(other.y2());

        Self {
            x: x1,
            y: y1,
            width: x2 - x1,
            height: y2 - y1,
        }
    }
}

// ============= TEXT ITEM TYPES =============

/// Represents a single text item extracted from a PDF.
///
/// # AGENTS.md Reference
///
/// This is the fundamental unit of text extraction. Each TextItem contains
/// spatial information (bbox), font metadata, and optional markup for
/// sub/superscript detection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextItem {
    /// Text content (may contain whitespace)
    pub text: String,
    /// Bounding box in PDF points
    pub bbox: Bbox,
    /// Font name (e.g., "Arial", "Times-Roman")
    pub font_name: String,
    /// Font size in points
    pub font_size: f64,
    /// Rotation angle in degrees (0, 90, 180, 270)
    pub rotation: f64,
    /// Optional markup information (sub/superscript)
    pub markup: Option<MarkupData>,
    /// Page number (1-indexed)
    pub page_number: usize,
    /// Whether this item came from OCR (vs native PDF text)
    pub from_ocr: bool,
    /// Confidence score (1.0 for native text, 0.0-1.0 for OCR)
    pub confidence: f64,
}

impl TextItem {
    /// Creates a new TextItem with validation.
    ///
    /// # Arguments
    ///
    /// * `text` - Text content
    /// * `bbox` - Bounding box
    /// * `font_name` - Font name
    /// * `font_size` - Font size in points
    /// * `rotation` - Rotation angle (must be 0, 90, 180, or 270)
    /// * `page_number` - Page number (1-indexed)
    ///
    /// # Errors
    ///
    /// Returns `TypeError::InvalidCoordinate` if rotation is invalid.
    pub fn new(
        text: String,
        bbox: Bbox,
        font_name: String,
        font_size: f64,
        rotation: f64,
        page_number: usize,
    ) -> TypeResult<Self> {
        // Validate rotation (AGENTS.md: handles 90°, 180°, 270°)
        if ![0.0, 90.0, 180.0, 270.0].contains(&rotation) {
            return Err(TypeError::InvalidCoordinate(format!(
                "Invalid rotation angle: {}. Must be 0, 90, 180, or 270.",
                rotation
            )));
        }

        Ok(Self {
            text,
            bbox,
            font_name,
            font_size,
            rotation,
            markup: None,
            page_number,
            from_ocr: false,
            confidence: 1.0,
        })
    }

    /// Creates a TextItem from OCR results.
    pub fn from_ocr(
        text: String,
        bbox: Bbox,
        confidence: f64,
        page_number: usize,
    ) -> TypeResult<Self> {
        let mut item = Self::new(text, bbox, "OCR".to_string(), 12.0, 0.0, page_number)?;
        item.from_ocr = true;
        item.confidence = confidence.clamp(0.0, 1.0);
        Ok(item)
    }

    /// Returns the baseline Y coordinate (bottom of text).
    #[inline]
    pub fn baseline(&self) -> f64 {
        self.bbox.y2()
    }

    /// Returns the top Y coordinate.
    #[inline]
    pub fn top(&self) -> f64 {
        self.bbox.y
    }

    /// Checks if this item is likely a superscript.
    pub fn is_superscript(&self, reference_font_size: f64) -> bool {
        self.font_size < reference_font_size * 0.7 && self.bbox.y < reference_font_size * 0.5
    }

    /// Checks if this item is likely a subscript.
    pub fn is_subscript(&self, reference_font_size: f64) -> bool {
        self.font_size < reference_font_size * 0.7 && self.bbox.y2() > reference_font_size * 1.5
    }
}

// ============= MARKUP DATA (Sub/Superscript) =============

/// Markup information for sub/superscript text.
///
/// # AGENTS.md Reference
///
/// Used in the processing pipeline to preserve mathematical and chemical
/// notation formatting in the output.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MarkupData {
    /// Type of markup
    pub markup_type: MarkupType,
    /// Original font size before markup adjustment
    pub original_font_size: f64,
    /// Vertical offset applied
    pub vertical_offset: f64,
}

/// Type of text markup.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MarkupType {
    /// Superscript (e.g., x², H₂O)
    Superscript,
    /// Subscript (e.g., H₂O, CO₂)
    Subscript,
    /// Bold text
    Bold,
    /// Italic text
    Italic,
    /// Underlined text
    Underline,
}

impl MarkupData {
    /// Creates new markup data for superscript.
    pub fn superscript(original_font_size: f64, vertical_offset: f64) -> Self {
        Self {
            markup_type: MarkupType::Superscript,
            original_font_size,
            vertical_offset,
        }
    }

    /// Creates new markup data for subscript.
    pub fn subscript(original_font_size: f64, vertical_offset: f64) -> Self {
        Self {
            markup_type: MarkupType::Subscript,
            original_font_size,
            vertical_offset,
        }
    }
}

// ============= ANCHOR SYSTEM (Spatial Grid Projection) =============

/// Anchor type for spatial layout reconstruction.
///
/// # AGENTS.md Reference
///
/// Key Design Decision #2: Anchor-based layout tracks text alignment
/// (left, right, center, floating) and carries alignment information
/// between lines via forward anchors.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum AnchorType {
    /// Left-aligned anchor
    Left,
    /// Right-aligned anchor
    Right,
    /// Center-aligned anchor
    Center,
    /// Floating (no specific alignment)
    Floating,
}

/// Represents an anchor point in the spatial grid.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Anchor {
    /// X coordinate of the anchor (rounded to 1/4 unit precision)
    pub x: f64,
    /// Anchor type (left, right, center, floating)
    pub anchor_type: AnchorType,
    /// Reference to another anchor (for forward anchor system)
    pub reference: Option<String>,
    /// Confidence in this anchor (0.0-1.0)
    pub confidence: f64,
}

impl Anchor {
    /// Creates a new anchor with precision rounding.
    ///
    /// # AGENTS.md Reference
    ///
    /// Anchor precision is 1/4 unit (0.25) for grid projection.
    pub fn new(x: f64, anchor_type: AnchorType) -> Self {
        Self {
            x: Self::round_to_precision(x),
            anchor_type,
            reference: None,
            confidence: 1.0,
        }
    }

    /// Rounds coordinate to 1/4 unit precision.
    #[inline]
    pub fn round_to_precision(x: f64) -> f64 {
        (x * 4.0).round() / 4.0
    }

    /// Creates a forward reference to another anchor.
    pub fn with_reference(mut self, reference: String) -> Self {
        self.reference = Some(reference);
        self
    }
}

/// Snap type for text alignment detection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SnapType {
    /// Snapped to left anchor
    Left,
    /// Snapped to right anchor
    Right,
    /// Snapped to center anchor
    Center,
    /// Floating (no snap)
    Floating,
}

// ============= PROJECTION TEXT BOX (Processing Pipeline) =============

/// Text box after grid projection processing.
///
/// # AGENTS.md Reference
///
/// This is the output of the grid projection algorithm (~1650 lines in TypeScript).
/// Contains all spatial and alignment information needed for final output.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectionTextBox {
    /// Base text item
    pub base: TextItem,
    /// Snap type (left, right, center, floating)
    pub snap: Option<SnapType>,
    /// Left anchor reference
    pub left_anchor: Option<String>,
    /// Right anchor reference
    pub right_anchor: Option<String>,
    /// Center anchor reference
    pub center_anchor: Option<String>,
    /// Whether this is a duplicate (to be removed in cleanup)
    pub is_dup: bool,
    /// Whether this item came from OCR
    pub from_ocr: bool,
    /// Column index (for multi-column detection)
    pub column_index: Option<usize>,
    /// Line index within the page
    pub line_index: Option<usize>,
}

impl ProjectionTextBox {
    /// Creates a new projection text box from a text item.
    pub fn from_text_item(item: TextItem) -> Self {
        let from_ocr = item.from_ocr;
        Self {
            base: item,
            snap: None,
            left_anchor: None,
            right_anchor: None,
            center_anchor: None,
            is_dup: false,
            from_ocr,
            column_index: None,
            line_index: None,
        }
    }

    /// Checks if this box has any anchor references.
    #[inline]
    pub fn has_anchors(&self) -> bool {
        self.left_anchor.is_some() || self.right_anchor.is_some() || self.center_anchor.is_some()
    }
}

// ============= PAGE & DOCUMENT TYPES =============

/// Represents a parsed page with all extracted content.
///
/// # AGENTS.md Reference
///
/// Output of the main parsing pipeline. Contains text items, images,
/// and metadata for a single page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedPage {
    /// Page number (1-indexed)
    pub page_number: usize,
    /// Page width in points
    pub width: f64,
    /// Page height in points
    pub height: f64,
    /// All text items on the page
    pub text_items: Vec<TextItem>,
    /// Text items after grid projection
    pub projected_boxes: Vec<ProjectionTextBox>,
    /// Assembled/output text after grid projection (used for text output format)
    pub text: String,
    /// Images on the page (for OCR)
    pub images: Vec<ImageData>,
    /// Page metadata
    pub metadata: PageMetadata,
}

impl ParsedPage {
    /// Creates a new parsed page.
    pub fn new(page_number: usize, width: f64, height: f64) -> Self {
        Self {
            page_number,
            width,
            height,
            text_items: Vec::new(),
            projected_boxes: Vec::new(),
            text: String::new(),
            images: Vec::new(),
            metadata: PageMetadata::default(),
        }
    }

    /// Returns the number of text items.
    #[inline]
    pub fn text_count(&self) -> usize {
        self.text_items.len()
    }

    /// Returns the number of images.
    #[inline]
    pub fn image_count(&self) -> usize {
        self.images.len()
    }

    /// Checks if the page is text-sparse (candidate for OCR).
    ///
    /// # AGENTS.md Reference
    ///
    /// Selective OCR: OCR only runs on pages/images where text extraction failed.
    pub fn is_text_sparse(&self, threshold: f64) -> bool {
        let text_area: f64 = self.text_items.iter().map(|item| item.bbox.area()).sum();
        let page_area = self.width * self.height;
        if page_area == 0.0 {
            return true;
        }
        text_area / page_area < threshold
    }
}

/// Image data for OCR processing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImageData {
    /// Image bounding box
    pub bbox: Bbox,
    /// Image data (base64 encoded or path)
    pub data: String,
    /// Image format (png, jpeg, etc.)
    pub format: String,
    /// Whether OCR has been applied
    pub ocr_applied: bool,
    /// OCR results if applied
    pub ocr_results: Vec<TextItem>,
}

/// Page metadata.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct PageMetadata {
    /// Page rotation (0, 90, 180, 270)
    pub rotation: f64,
    /// Number of columns detected
    pub column_count: usize,
    /// Language detected (for OCR)
    pub language: Option<String>,
    /// Additional metadata (key-value pairs)
    pub extra: HashMap<String, String>,
}

// ============= PROCESSING CONFIGURATION =============

/// Configuration for the processing pipeline.
///
/// # AGENTS.md Reference
///
/// Key Design Decision #4: Configuration merging uses default-first approach.
/// Configuration flows: defaults → file config → CLI options.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessingConfig {
    /// Y-tolerance for line grouping (points)
    pub y_tolerance: f64,
    /// Anchor precision (1/4 unit = 0.25)
    pub anchor_precision: f64,
    /// Whether OCR is enabled
    pub ocr_enabled: bool,
    /// Only run OCR on images without text
    pub ocr_only_on_images: bool,
    /// OCR confidence threshold (0.0-1.0)
    pub ocr_confidence_threshold: f64,
    /// Maximum images to OCR per page
    pub max_images_per_page: usize,
    /// Text sparsity threshold for OCR (0.0-1.0)
    pub text_sparsity_threshold: f64,
    /// Overlap threshold for deduplication (0.0-1.0)
    pub overlap_threshold: f64,
    /// Whether to detect columns
    pub detect_columns: bool,
    /// Whether to handle rotation
    pub handle_rotation: bool,
    /// Output format (json, text)
    pub output_format: OutputFormat,
    /// Maximum number of pages to extract (0 = all)
    pub max_pages: usize,
    /// Target pages specification (e.g., "1-5,10,15-20")
    pub target_pages: Option<String>,
}

impl Default for ProcessingConfig {
    /// Default configuration values.
    ///
    /// # AGENTS.md Reference
    ///
    /// These defaults are designed to match the TypeScript version behavior
    /// for compatibility.
    fn default() -> Self {
        Self {
            y_tolerance: 3.0,
            anchor_precision: 0.25,
            ocr_enabled: true,
            ocr_only_on_images: true,
            ocr_confidence_threshold: 0.1,
            max_images_per_page: 10,
            text_sparsity_threshold: 0.3,
            overlap_threshold: 0.5,
            detect_columns: true,
            handle_rotation: true,
            output_format: OutputFormat::Json,
            max_pages: 0,
            target_pages: None,
        }
    }
}

impl ProcessingConfig {
    /// Creates a new config with builder pattern.
    pub fn builder() -> ProcessingConfigBuilder {
        ProcessingConfigBuilder::new()
    }

    /// Validates the configuration.
    pub fn validate(&self) -> TypeResult<()> {
        if self.y_tolerance < 0.0 {
            return Err(TypeError::InvalidCoordinate(
                "y_tolerance must be non-negative".to_string(),
            ));
        }
        if self.anchor_precision <= 0.0 {
            return Err(TypeError::InvalidCoordinate(
                "anchor_precision must be positive".to_string(),
            ));
        }
        if self.ocr_confidence_threshold < 0.0 || self.ocr_confidence_threshold > 1.0 {
            return Err(TypeError::InvalidCoordinate(
                "ocr_confidence_threshold must be between 0.0 and 1.0".to_string(),
            ));
        }
        Ok(())
    }
}

/// Builder for ProcessingConfig.
#[derive(Debug, Default)]
pub struct ProcessingConfigBuilder {
    config: ProcessingConfig,
}

impl ProcessingConfigBuilder {
    /// Creates a new builder with default values.
    pub fn new() -> Self {
        Self {
            config: ProcessingConfig::default(),
        }
    }

    /// Sets the Y-tolerance for line grouping (points).
    pub fn y_tolerance(mut self, value: f64) -> Self {
        self.config.y_tolerance = value;
        self
    }

    /// Sets the anchor precision for grid snapping.
    pub fn anchor_precision(mut self, value: f64) -> Self {
        self.config.anchor_precision = value;
        self
    }

    /// Enables or disables OCR processing.
    pub fn ocr_enabled(mut self, value: bool) -> Self {
        self.config.ocr_enabled = value;
        self
    }

    /// Sets whether OCR runs only on embedded images.
    pub fn ocr_only_on_images(mut self, value: bool) -> Self {
        self.config.ocr_only_on_images = value;
        self
    }

    /// Sets the minimum OCR confidence threshold (0.0-1.0).
    pub fn ocr_confidence_threshold(mut self, value: f64) -> Self {
        self.config.ocr_confidence_threshold = value;
        self
    }

    /// Sets the maximum number of images to OCR per page.
    pub fn max_images_per_page(mut self, value: usize) -> Self {
        self.config.max_images_per_page = value;
        self
    }

    /// Sets the text sparsity threshold for OCR triggering.
    pub fn text_sparsity_threshold(mut self, value: f64) -> Self {
        self.config.text_sparsity_threshold = value;
        self
    }

    /// Sets the overlap threshold for OCR deduplication (0.0-1.0).
    pub fn overlap_threshold(mut self, value: f64) -> Self {
        self.config.overlap_threshold = value;
        self
    }

    /// Enables or disables multi-column detection.
    pub fn detect_columns(mut self, value: bool) -> Self {
        self.config.detect_columns = value;
        self
    }

    /// Enables or disables rotation handling (90/180/270 degrees).
    pub fn handle_rotation(mut self, value: bool) -> Self {
        self.config.handle_rotation = value;
        self
    }

    /// Sets the output format (JSON, Text, Markdown).
    pub fn output_format(mut self, value: OutputFormat) -> Self {
        self.config.output_format = value;
        self
    }

    /// Builds and validates the final configuration.
    pub fn build(self) -> TypeResult<ProcessingConfig> {
        self.config.validate()?;
        Ok(self.config)
    }
}

// ============= OUTPUT FORMAT =============

/// Output format for parsed documents.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    /// JSON output with full metadata
    #[default]
    Json,
    /// Plain text output
    Text,
    /// Markdown output (future)
    Markdown,
}

// ============= PARSED DOCUMENT =============

/// Complete parsed document result.
///
/// # AGENTS.md Reference
///
/// This is the final output of the LiteParse pipeline, compatible with
/// the TypeScript version output format.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedDocument {
    /// Document metadata
    pub metadata: DocumentMetadata,
    /// All pages
    pub pages: Vec<ParsedPage>,
    /// Processing configuration used
    pub config: ProcessingConfig,
    /// Processing statistics
    pub stats: ProcessingStats,
}

/// Document-level metadata.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct DocumentMetadata {
    /// Document title
    pub title: Option<String>,
    /// Document author
    pub author: Option<String>,
    /// Number of pages
    pub page_count: usize,
    /// PDF version
    pub pdf_version: Option<String>,
    /// Creation date
    pub creation_date: Option<String>,
    /// Modification date
    pub modification_date: Option<String>,
    /// Additional metadata
    pub extra: HashMap<String, String>,
}

/// Processing statistics.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ProcessingStats {
    /// Total processing time in milliseconds
    pub total_time_ms: f64,
    /// PDF parsing time in milliseconds
    pub parse_time_ms: f64,
    /// OCR time in milliseconds
    pub ocr_time_ms: f64,
    /// Grid projection time in milliseconds
    pub projection_time_ms: f64,
    /// Number of text items extracted
    pub text_items_count: usize,
    /// Number of images processed
    pub images_processed: usize,
    /// Number of OCR results
    pub ocr_results_count: usize,
    /// Number of duplicates removed
    pub duplicates_removed: usize,
}

// ============= UTILITY TRAITS =============

/// Trait for types that can be converted to bounding boxes.
pub trait ToBbox {
    /// Converts this type to its bounding box representation.
    fn to_bbox(&self) -> Bbox;
}

impl ToBbox for Bbox {
    fn to_bbox(&self) -> Bbox {
        self.clone()
    }
}

impl ToBbox for TextItem {
    fn to_bbox(&self) -> Bbox {
        self.bbox.clone()
    }
}

impl ToBbox for ProjectionTextBox {
    fn to_bbox(&self) -> Bbox {
        self.base.bbox.clone()
    }
}

// ============= TESTS =============

#[cfg(test)]
mod tests {
    use super::*;

    // ============= Bbox Tests =============

    #[test]
    fn test_bbox_creation() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        assert_eq!(bbox.x, 10.0);
        assert_eq!(bbox.y, 20.0);
        assert_eq!(bbox.width, 100.0);
        assert_eq!(bbox.height, 50.0);
    }

    #[test]
    fn test_bbox_invalid_width() {
        let result = Bbox::new(10.0, 20.0, -100.0, 50.0);
        assert!(result.is_err());
        assert!(matches!(result, Err(TypeError::InvalidBbox(_))));
    }

    #[test]
    fn test_bbox_invalid_height() {
        let result = Bbox::new(10.0, 20.0, 100.0, -50.0);
        assert!(result.is_err());
        assert!(matches!(result, Err(TypeError::InvalidBbox(_))));
    }

    #[test]
    fn test_bbox_x2_y2() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        assert_eq!(bbox.x2(), 110.0);
        assert_eq!(bbox.y2(), 70.0);
    }

    #[test]
    fn test_bbox_center() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let (cx, cy) = bbox.center();
        assert_eq!(cx, 60.0);
        assert_eq!(cy, 45.0);
    }

    #[test]
    fn test_bbox_overlaps() {
        let bbox1 = Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap();
        let bbox2 = Bbox::new(50.0, 50.0, 100.0, 100.0).unwrap();
        let bbox3 = Bbox::new(200.0, 200.0, 100.0, 100.0).unwrap();

        assert!(bbox1.overlaps(&bbox2));
        assert!(!bbox1.overlaps(&bbox3));
    }

    #[test]
    fn test_bbox_overlap_ratio() {
        let bbox1 = Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap();
        let bbox2 = Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap();
        let bbox3 = Bbox::new(50.0, 50.0, 100.0, 100.0).unwrap();

        assert_eq!(bbox1.overlap_ratio(&bbox2), 1.0);
        assert!(bbox1.overlap_ratio(&bbox3) > 0.0);
        assert!(bbox1.overlap_ratio(&bbox3) < 1.0);
    }

    #[test]
    fn test_bbox_merge() {
        let bbox1 = Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap();
        let bbox2 = Bbox::new(50.0, 50.0, 100.0, 100.0).unwrap();
        let merged = bbox1.merge(&bbox2);

        assert_eq!(merged.x, 0.0);
        assert_eq!(merged.y, 0.0);
        assert_eq!(merged.width, 150.0);
        assert_eq!(merged.height, 150.0);
    }

    #[test]
    fn test_bbox_area() {
        let bbox = Bbox::new(0.0, 0.0, 100.0, 50.0).unwrap();
        assert_eq!(bbox.area(), 5000.0);
    }

    // ============= Anchor Tests =============

    #[test]
    fn test_anchor_precision_rounding() {
        assert_eq!(Anchor::round_to_precision(1.12), 1.0);
        assert_eq!(Anchor::round_to_precision(1.37), 1.25);
        assert_eq!(Anchor::round_to_precision(1.62), 1.5);
        assert_eq!(Anchor::round_to_precision(1.87), 1.75);
        assert_eq!(Anchor::round_to_precision(1.88), 2.0);
    }

    #[test]
    fn test_anchor_creation() {
        let anchor = Anchor::new(10.5, AnchorType::Left);
        assert_eq!(anchor.x, 10.5);
        assert_eq!(anchor.anchor_type, AnchorType::Left);
        assert_eq!(anchor.confidence, 1.0);
    }

    #[test]
    fn test_anchor_with_reference() {
        let anchor = Anchor::new(10.0, AnchorType::Right).with_reference("anchor_1".to_string());
        assert_eq!(anchor.reference, Some("anchor_1".to_string()));
    }

    // ============= TextItem Tests =============

    #[test]
    fn test_text_item_creation() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let item =
            TextItem::new("Hello".to_string(), bbox, "Arial".to_string(), 12.0, 0.0, 1).unwrap();

        assert_eq!(item.text, "Hello");
        assert_eq!(item.font_name, "Arial");
        assert_eq!(item.font_size, 12.0);
        assert!(!item.from_ocr);
        assert_eq!(item.confidence, 1.0);
    }

    #[test]
    fn test_text_item_invalid_rotation() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let result = TextItem::new(
            "Hello".to_string(),
            bbox,
            "Arial".to_string(),
            12.0,
            45.0,
            1,
        );

        assert!(result.is_err());
        assert!(matches!(result, Err(TypeError::InvalidCoordinate(_))));
    }

    #[test]
    fn test_text_item_from_ocr() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let item = TextItem::from_ocr("OCR Text".to_string(), bbox, 0.85, 1).unwrap();

        assert!(item.from_ocr);
        assert_eq!(item.confidence, 0.85);
        assert_eq!(item.font_name, "OCR");
    }

    #[test]
    fn test_text_item_superscript_detection() {
        let bbox = Bbox::new(10.0, 5.0, 50.0, 8.0).unwrap();
        let item = TextItem::new("2".to_string(), bbox, "Arial".to_string(), 8.0, 0.0, 1).unwrap();

        assert!(item.is_superscript(12.0));
    }

    #[test]
    fn test_text_item_subscript_detection() {
        let bbox = Bbox::new(10.0, 20.0, 50.0, 8.0).unwrap();
        let item = TextItem::new("2".to_string(), bbox, "Arial".to_string(), 8.0, 0.0, 1).unwrap();

        assert!(item.is_subscript(12.0));
    }

    // ============= ProjectionTextBox Tests =============

    #[test]
    fn test_projection_text_box_creation() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let item =
            TextItem::new("Test".to_string(), bbox, "Arial".to_string(), 12.0, 0.0, 1).unwrap();

        let box_item = ProjectionTextBox::from_text_item(item.clone());

        assert_eq!(box_item.base.text, "Test");
        assert!(!box_item.is_dup);
        assert!(!box_item.has_anchors());
    }

    #[test]
    fn test_projection_text_box_has_anchors() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let item =
            TextItem::new("Test".to_string(), bbox, "Arial".to_string(), 12.0, 0.0, 1).unwrap();

        let mut box_item = ProjectionTextBox::from_text_item(item);
        assert!(!box_item.has_anchors());

        box_item.left_anchor = Some("anchor_1".to_string());
        assert!(box_item.has_anchors());
    }

    // ============= ProcessingConfig Tests =============

    #[test]
    fn test_processing_config_default() {
        let config = ProcessingConfig::default();

        assert_eq!(config.y_tolerance, 3.0);
        assert_eq!(config.anchor_precision, 0.25);
        assert!(config.ocr_enabled);
        assert!(config.ocr_only_on_images);
        assert_eq!(config.ocr_confidence_threshold, 0.1);
        assert_eq!(config.max_images_per_page, 10);
        assert_eq!(config.overlap_threshold, 0.5);
    }

    #[test]
    fn test_processing_config_builder() {
        let config = ProcessingConfig::builder()
            .y_tolerance(5.0)
            .ocr_enabled(false)
            .detect_columns(false)
            .build()
            .unwrap();

        assert_eq!(config.y_tolerance, 5.0);
        assert!(!config.ocr_enabled);
        assert!(!config.detect_columns);
    }

    #[test]
    fn test_processing_config_validation() {
        let config = ProcessingConfig::builder().y_tolerance(-1.0).build();

        assert!(config.is_err());
        assert!(matches!(config, Err(TypeError::InvalidCoordinate(_))));
    }

    #[test]
    fn test_processing_config_validation_confidence() {
        let config = ProcessingConfig::builder()
            .ocr_confidence_threshold(1.5)
            .build();

        assert!(config.is_err());
    }

    // ============= ParsedPage Tests =============

    #[test]
    fn test_parsed_page_creation() {
        let page = ParsedPage::new(1, 612.0, 792.0);

        assert_eq!(page.page_number, 1);
        assert_eq!(page.width, 612.0);
        assert_eq!(page.height, 792.0);
        assert!(page.text_items.is_empty());
        assert!(page.images.is_empty());
    }

    #[test]
    fn test_parsed_page_text_count() {
        let mut page = ParsedPage::new(1, 612.0, 792.0);
        assert_eq!(page.text_count(), 0);

        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let item =
            TextItem::new("Test".to_string(), bbox, "Arial".to_string(), 12.0, 0.0, 1).unwrap();
        page.text_items.push(item);

        assert_eq!(page.text_count(), 1);
    }

    #[test]
    fn test_parsed_page_is_text_sparse() {
        let mut page = ParsedPage::new(1, 612.0, 792.0);

        // Empty page should be text-sparse
        assert!(page.is_text_sparse(0.3));

        // Add text covering 50% of page
        let bbox = Bbox::new(0.0, 0.0, 612.0, 396.0).unwrap();
        let item =
            TextItem::new("Test".to_string(), bbox, "Arial".to_string(), 12.0, 0.0, 1).unwrap();
        page.text_items.push(item);

        assert!(!page.is_text_sparse(0.3));
    }

    // ============= Serialization Tests =============

    #[test]
    fn test_bbox_serialization() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let json = serde_json::to_string(&bbox).unwrap();

        assert!(json.contains("\"x\":10.0"));
        assert!(json.contains("\"y\":20.0"));

        let deserialized: Bbox = serde_json::from_str(&json).unwrap();
        assert_eq!(bbox, deserialized);
    }

    #[test]
    fn test_anchor_type_serialization() {
        let anchor_type = AnchorType::Left;
        let json = serde_json::to_string(&anchor_type).unwrap();
        assert_eq!(json, "\"left\"");

        let deserialized: AnchorType = serde_json::from_str(&json).unwrap();
        assert_eq!(anchor_type, deserialized);
    }

    #[test]
    fn test_output_format_serialization() {
        let format = OutputFormat::Json;
        let json = serde_json::to_string(&format).unwrap();
        assert_eq!(json, "\"json\"");
    }

    // ============= MarkupData Tests =============

    #[test]
    fn test_markup_data_superscript() {
        let markup = MarkupData::superscript(12.0, 5.0);
        assert_eq!(markup.markup_type, MarkupType::Superscript);
        assert_eq!(markup.original_font_size, 12.0);
        assert_eq!(markup.vertical_offset, 5.0);
    }

    #[test]
    fn test_markup_data_subscript() {
        let markup = MarkupData::subscript(12.0, -5.0);
        assert_eq!(markup.markup_type, MarkupType::Subscript);
        assert_eq!(markup.original_font_size, 12.0);
        assert_eq!(markup.vertical_offset, -5.0);
    }

    // ============= ToBbox Trait Tests =============

    #[test]
    fn test_to_bbox_trait() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let result = bbox.to_bbox();
        assert_eq!(bbox, result);
    }

    #[test]
    fn test_to_bbox_text_item() {
        let bbox = Bbox::new(10.0, 20.0, 100.0, 50.0).unwrap();
        let item = TextItem::new(
            "Test".to_string(),
            bbox.clone(),
            "Arial".to_string(),
            12.0,
            0.0,
            1,
        )
        .unwrap();

        let result = item.to_bbox();
        assert_eq!(bbox, result);
    }
}
