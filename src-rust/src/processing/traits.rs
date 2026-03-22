//! Processing pipeline trait definitions.
//!
//! These traits define the contracts (interfaces) for the processing pipeline,
//! following the Dependency Inversion Principle (SOLID "D"). The core domain
//! logic depends on these abstractions, not on concrete implementations.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────┐
//! │                  Domain Layer                        │
//! │  (traits.rs - contracts only, no implementation)     │
//! │                                                     │
//! │  GridProjector ─── BboxBuilder ─── TextCleaner      │
//! │  OcrProcessor  ─── TextTransformer ─── MarkupTagger │
//! └──────────────────────┬──────────────────────────────┘
//! ┌──────────────────────┴──────────────────────────────┐
//! │              Implementation Layer                    │
//! │  (grid_projection.rs, bbox.rs, clean_text.rs, etc.) │
//! │  Concrete implementations of each trait              │
//! └─────────────────────────────────────────────────────┘
//! ```
//!
//! # Mapping to TypeScript Source
//!
//! | Trait              | TypeScript Source         | Purpose                                    |
//! |--------------------|--------------------------|---------------------------------------------|
//! | `GridProjector`    | `gridProjection.ts`      | Spatial text layout reconstruction (~1700 lines) |
//! | `BboxBuilder`      | `bbox.ts`                | Bounding box construction + OCR filtering   |
//! | `TextCleaner`      | `cleanText.ts`           | Post-processing margin/whitespace cleanup   |
//! | `OcrProcessor`     | `ocrUtils.ts`            | OCR result parsing + coordinate conversion  |
//! | `TextTransformer`  | `textUtils.ts`           | Unicode sub/superscript + artifact cleaning |
//! | `MarkupTagger`     | `markupUtils.ts`         | Inline markup tag application               |

use crate::core::types::{
    Bbox, ImageData, ParsedPage, ProcessingConfig, ProjectionTextBox, TextItem,
};

// =============================================================================
// ERROR TYPE FOR PROCESSING OPERATIONS
// =============================================================================

/// Errors that can occur during processing pipeline operations.
#[derive(Debug, thiserror::Error)]
pub enum ProcessingError {
    /// Error during grid projection
    #[error("Grid projection failed: {0}")]
    GridProjection(String),

    /// Error during bounding box construction
    #[error("Bbox construction failed: {0}")]
    BboxConstruction(String),

    /// Error during text cleanup
    #[error("Text cleanup failed: {0}")]
    TextCleanup(String),

    /// Error during OCR processing
    #[error("OCR processing failed: {0}")]
    OcrProcessing(String),

    /// Error during text transformation
    #[error("Text transformation failed: {0}")]
    TextTransformation(String),

    /// Invalid configuration
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
}

/// Result type alias for processing operations.
pub type ProcessingResult<T> = Result<T, ProcessingError>;

// =============================================================================
// FORWARD ANCHORS (Cross-page alignment state)
// =============================================================================

/// Forward anchor state carried between pages.
///
/// # AGENTS.md Reference
///
/// Forward anchors carry alignment information across pages when
/// `preserve_layout_alignment_across_pages` is enabled. This ensures
/// consistent column positions across the entire document.
///
/// Maps anchor position (as string key) to x-coordinate.
pub type ForwardAnchors = std::collections::HashMap<String, f64>;

/// Snap classification maps for a single line of text.
///
/// Groups text box indices by their detected alignment snap type.
#[derive(Debug, Clone, Default)]
pub struct SnapMaps {
    /// Indices of text boxes snapped to left anchors
    pub left: Vec<usize>,
    /// Indices of text boxes snapped to right anchors
    pub right: Vec<usize>,
    /// Indices of text boxes snapped to center anchors
    pub center: Vec<usize>,
    /// Indices of floating (unaligned/justified) text boxes
    pub floating: Vec<usize>,
}

// =============================================================================
// GRID PROJECTOR TRAIT
// =============================================================================

/// Core trait for spatial text layout reconstruction.
///
/// # AGENTS.md Reference
///
/// This is the most complex part of the codebase (~1700 lines in TypeScript).
/// The grid projector:
/// 1. Groups text boxes into lines by Y-coordinate
/// 2. Extracts anchor points (left, right, center alignments)
/// 3. Detects snap types for each text box
/// 4. Projects text onto a character grid with proper spacing
/// 5. Handles rotation (90, 180, 270 degrees)
/// 6. Detects and preserves multi-column layouts
/// 7. Carries forward anchors across pages
///
/// # SOLID Compliance
///
/// - **S** (Single Responsibility): Only responsible for spatial projection
/// - **O** (Open/Closed): Extensible via trait methods without modifying core
/// - **L** (Liskov): Any implementation must produce compatible output
/// - **I** (Interface Segregation): Sub-operations split into focused methods
/// - **D** (Dependency Inversion): Core logic depends on this trait, not concrete impl
pub trait GridProjector {
    /// Projects all pages through the spatial grid projection pipeline.
    ///
    /// This is the main entry point, equivalent to `projectPagesToGrid()` in TypeScript.
    ///
    /// # Arguments
    /// * `pages` - Page data with text items and images
    /// * `config` - Processing configuration
    ///
    /// # Returns
    /// Parsed pages with projected text and spatial layout
    fn project_pages_to_grid(
        &self,
        pages: &[PageData],
        config: &ProcessingConfig,
    ) -> ProcessingResult<Vec<ParsedPage>>;

    /// Groups text boxes into lines based on Y-coordinate proximity.
    ///
    /// Equivalent to `bboxToLine()` in TypeScript.
    ///
    /// # Algorithm
    /// - Y-tolerance: `max(median_height * 0.5, 5.0)`
    /// - Merges adjacent boxes with overlapping heights and small gaps
    /// - Detects subscripts (< 70% height, below baseline)
    /// - Detects superscripts (< 70% height, above baseline)
    /// - Protects table numbers from incorrect merging
    fn group_into_lines(
        &self,
        text_boxes: &[ProjectionTextBox],
        median_width: f64,
        median_height: f64,
        page_width: Option<f64>,
    ) -> ProcessingResult<Vec<Vec<ProjectionTextBox>>>;

    /// Projects a single page's text onto a character grid.
    ///
    /// Equivalent to `projectToGrid()` in TypeScript.
    ///
    /// # Arguments
    /// * `config` - Processing configuration
    /// * `page` - Page data
    /// * `projection_boxes` - Text boxes after bbox building
    /// * `prev_anchors` - Forward anchors from previous page
    /// * `total_pages` - Total number of pages in document
    ///
    /// # Returns
    /// Tuple of (projected text, updated forward anchors for next page)
    fn project_to_grid(
        &self,
        config: &ProcessingConfig,
        page: &PageData,
        projection_boxes: &[ProjectionTextBox],
        prev_anchors: &ForwardAnchors,
        total_pages: usize,
    ) -> ProcessingResult<(String, ForwardAnchors)>;

    /// Handles rotation reading order for rotated text items.
    ///
    /// Groups text by rotation value, transforms coordinates for proper
    /// reading order (90/270 non-overlapping vs overlapping, 180 flip).
    fn handle_rotation_reading_order(
        &self,
        text_boxes: &mut [ProjectionTextBox],
    ) -> ProcessingResult<()>;

    /// Compresses sparse blocks (> 80% whitespace) to reduce output size.
    fn fix_sparse_blocks(&self, text: &str) -> ProcessingResult<String>;
}

// =============================================================================
// BBOX BUILDER TRAIT
// =============================================================================

/// Trait for bounding box construction and OCR integration.
///
/// # AGENTS.md Reference
///
/// Converts raw text items to `ProjectionTextBox`, processes embedded images
/// for OCR, and filters OCR results by confidence, spatial overlap, and
/// content deduplication.
///
/// # Key Constants (from TypeScript)
/// - `OCR_CONFIDENCE_THRESHOLD = 0.1`
/// - `OCR_OVERLAP_THRESHOLD = 0.5`
/// - `MAX_IMAGES_PER_PAGE = 10`
/// - `MIN_IMAGE_DIMENSION = 12`
/// - `MIN_IMAGE_AREA = 200`
pub trait BboxBuilder {
    /// Builds projection text boxes from page data.
    ///
    /// Equivalent to `buildBbox()` in TypeScript.
    /// Unifies native PDF text items with OCR results.
    fn build_bbox(
        &self,
        page_data: &PageData,
        config: &ProcessingConfig,
    ) -> ProcessingResult<Vec<ProjectionTextBox>>;

    /// Filters images suitable for OCR processing.
    ///
    /// Equivalent to `filterImagesForOCR()` in TypeScript.
    /// Filters by: type exclusion, viewport bounds, minimum dimensions,
    /// minimum area, and maximum count per page.
    fn filter_images_for_ocr(
        &self,
        images: &[ImageData],
        page_width: f64,
        page_height: f64,
    ) -> Vec<ImageData>;

    /// Constructs simple bounding boxes from text items.
    ///
    /// Equivalent to `buildBoundingBoxes()` in TypeScript.
    fn build_bounding_boxes(&self, text_items: &[TextItem]) -> Vec<Bbox>;

    /// Checks if an OCR result overlaps with existing text.
    ///
    /// Returns true if overlap exceeds the configured threshold (default 50%).
    fn is_ocr_duplicate(
        &self,
        ocr_bbox: &Bbox,
        existing_boxes: &[ProjectionTextBox],
        threshold: f64,
    ) -> bool;
}

// =============================================================================
// TEXT CLEANER TRAIT
// =============================================================================

/// Trait for post-processing text cleanup.
///
/// # AGENTS.md Reference
///
/// Per-page margin removal and whitespace cleanup:
/// - Detects left margin (consistent leading whitespace)
/// - Removes top/bottom margins (empty lines)
/// - Trims right margins (trailing whitespace)
/// - Removes null characters (`\u{0000}`)
pub trait TextCleaner {
    /// Cleans raw extracted text by removing margins and artifacts.
    ///
    /// Equivalent to `cleanRawText()` in TypeScript.
    /// Mutates pages in place for efficiency.
    fn clean_raw_text(
        &self,
        pages: &mut [ParsedPage],
        config: &ProcessingConfig,
    ) -> ProcessingResult<()>;

    /// Detects the left margin (minimum consistent leading whitespace).
    fn detect_left_margin(&self, text: &str) -> usize;

    /// Removes empty lines from top and bottom of text.
    fn trim_vertical_margins(&self, text: &str) -> String;

    /// Removes null characters and other control characters.
    fn remove_control_chars(&self, text: &str) -> String;
}

// =============================================================================
// OCR PROCESSOR TRAIT
// =============================================================================

/// Trait for OCR result parsing and coordinate conversion.
///
/// # AGENTS.md Reference
///
/// Converts OCR bounding boxes from image space to page space using
/// coordinate ratios (`x_ratio`, `y_ratio`). Supports multiple OCR formats
/// (EasyOCR stdout, HTTP JSON responses).
pub trait OcrProcessor {
    /// Parses OCR results from an image into text items.
    ///
    /// Equivalent to `parseImageOcrBlocks()` in TypeScript.
    /// Converts from image-space coordinates to page-space coordinates.
    fn parse_image_ocr_blocks(&self, image: &ImageData) -> ProcessingResult<Vec<OcrBlock>>;

    /// Parses EasyOCR stdout format results.
    ///
    /// Format: `([[x1,y1], [x2,y2], [x3,y3], [x4,y4]], 'text', confidence)`
    fn parse_easyocr_output(&self, stdout: &str) -> ProcessingResult<Vec<OcrBlock>>;
}

/// Represents a single OCR detection block.
#[derive(Debug, Clone)]
pub struct OcrBlock {
    /// Detected text content
    pub content: String,
    /// Page-space x coordinate
    pub x: f64,
    /// Page-space y coordinate
    pub y: f64,
    /// Page-space width
    pub w: f64,
    /// Page-space height
    pub h: f64,
    /// Raw image-space x coordinate
    pub rx: f64,
    /// Raw image-space y coordinate
    pub ry: f64,
    /// Raw image-space width
    pub rw: f64,
    /// Raw image-space height
    pub rh: f64,
    /// OCR confidence score (0.0 - 1.0)
    pub confidence: f64,
}

// =============================================================================
// TEXT TRANSFORMER TRAIT
// =============================================================================

/// Trait for Unicode text transformations and OCR artifact cleaning.
///
/// # AGENTS.md Reference
///
/// Handles:
/// - Subscript conversion: `H2O` -> `H₂O` (Unicode subscript chars)
/// - Superscript conversion: `x2` -> `x²` (Unicode superscript chars)
/// - OCR table artifact cleaning: `44520]` -> `44,520`
pub trait TextTransformer {
    /// Converts a string to Unicode subscript characters.
    ///
    /// Returns original string unchanged if any character lacks a subscript equivalent.
    fn to_subscript(&self, input: &str) -> String;

    /// Converts a string to Unicode superscript characters.
    ///
    /// Returns original string unchanged if any character lacks a superscript equivalent.
    fn to_superscript(&self, input: &str) -> String;

    /// Cleans OCR artifacts common in table recognition.
    ///
    /// Removes misread table borders like `44520]` -> `44,520`.
    fn clean_ocr_table_artifacts(&self, text: &str) -> String;
}

// =============================================================================
// MARKUP TAGGER TRAIT
// =============================================================================

/// Trait for inline markup tag application.
///
/// # AGENTS.md Reference
///
/// Applies inline formatting tags based on PDF annotation data:
/// - Strikeout: `~~text~~`
/// - Underline: `__text__`
/// - Squiggly: `__text__`
/// - Highlight: `==text==`
pub trait MarkupTagger {
    /// Applies markup tags to text based on markup data.
    ///
    /// Equivalent to `applyMarkupTags()` in TypeScript.
    fn apply_markup_tags(&self, markup: &MarkupTagData, text: &str) -> String;
}

/// Markup tag specification for inline formatting.
#[derive(Debug, Clone)]
pub struct MarkupTagData {
    /// Type of markup to apply
    pub tag_type: MarkupTagType,
    /// Start character offset
    pub start: usize,
    /// End character offset
    pub end: usize,
}

/// Types of inline markup tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkupTagType {
    /// Strikethrough: ~~text~~
    Strikeout,
    /// Underline: __text__
    Underline,
    /// Squiggly underline: __text__
    Squiggly,
    /// Highlight: ==text==
    Highlight,
}

// =============================================================================
// PAGE DATA (Input to processing pipeline)
// =============================================================================

/// Raw page data as input to the processing pipeline.
///
/// This represents the data received from the PDF engine (PDF.js / PDFium)
/// before any processing. It is the input to `GridProjector::project_pages_to_grid()`.
#[derive(Debug, Clone)]
pub struct PageData {
    /// Page number (1-indexed)
    pub page_number: usize,
    /// Page width in PDF points
    pub width: f64,
    /// Page height in PDF points
    pub height: f64,
    /// Raw text items extracted by PDF engine
    pub text_items: Vec<TextItem>,
    /// Embedded images (candidates for OCR)
    pub images: Vec<ImageData>,
    /// Page rotation from PDF metadata (0, 90, 180, 270)
    pub rotation: f64,
    /// Rendered page image as PNG bytes (for selective OCR).
    /// Populated by PDFium engine when OCR is enabled.
    pub rendered_image: Option<RenderedPage>,
}

/// Pre-rendered page image for OCR processing.
#[derive(Debug, Clone)]
pub struct RenderedPage {
    /// PNG image bytes.
    pub png_data: Vec<u8>,
    /// Image width in pixels.
    pub width_px: u32,
    /// Image height in pixels.
    pub height_px: u32,
    /// DPI used for rendering.
    pub dpi: u32,
}

// =============================================================================
// PROCESSING PIPELINE ORCHESTRATOR TRAIT
// =============================================================================

/// Orchestrates the full processing pipeline.
///
/// Composes all processing traits into a single pipeline that transforms
/// raw `PageData` into `ParsedPage` output. This is the top-level trait
/// that consumers of the library interact with.
///
/// # Data Flow
///
/// ```text
/// PageData[]
///   → BboxBuilder::build_bbox()          [unify text + OCR]
///   → GridProjector::handle_rotation()   [fix rotated text]
///   → GridProjector::group_into_lines()  [line detection]
///   → GridProjector::project_to_grid()   [spatial projection]
///   → MarkupTagger::apply_markup_tags()  [formatting]
///   → GridProjector::fix_sparse_blocks() [compress whitespace]
///   → TextCleaner::clean_raw_text()      [margin cleanup]
///   → ParsedPage[]
/// ```
pub trait ProcessingPipeline {
    /// Processes all pages through the full extraction pipeline.
    fn process(
        &self,
        pages: &[PageData],
        config: &ProcessingConfig,
    ) -> ProcessingResult<Vec<ParsedPage>>;
}
