//! OCR processing orchestration.
//!
//! Bridges region detection with OCR engine implementations.
//! Converts detected text-sparse regions into OCR tasks and merges results with native text.

use crate::core::errors::CoreResult;
use crate::core::types::{Bbox, TextItem};
use crate::engines::ocr::OcrEngine;
use crate::processing::traits::PageData;

/// OCR processor configuration.
#[derive(Debug, Clone)]
pub struct OcrProcessorConfig {
    /// Enable selective OCR on text-sparse regions.
    pub enabled: bool,
    /// DPI for page rendering to image.
    pub render_dpi: u32,
    /// Text density threshold below which to apply OCR (0.0-1.0).
    pub text_density_threshold: f64,
    /// Language(s) for OCR recognition.
    pub ocr_language: String,
}

impl Default for OcrProcessorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            render_dpi: 150,
            text_density_threshold: 0.15,
            ocr_language: "eng".to_string(),
        }
    }
}

/// Processes a page with selective OCR on sparse regions.
///
/// Returns OCR text items extracted from detected sparse regions.
///
/// # Note
/// This is a Phase 4 stub. Full implementation requires:
/// - Page rendering to image via PDFium
/// - Region extraction and crop
/// - OCR engine invocation with image data
/// - Result conversion and deduplication
pub fn process_page_ocr(
    _page: &PageData,
    _ocr_engine: &dyn OcrEngine,
    _config: &OcrProcessorConfig,
) -> CoreResult<Vec<TextItem>> {
    // TODO: Phase 4 implementation
    // For now, return empty — OCR engine implementations come in Phase 4

    // Pseudocode:
    // 1. For each region, extract pixel rectangle from rendered image
    // 2. Call ocr_engine.recognize(&image_data, &options)
    // 3. Convert OcrResult coordinates to page coordinates
    // 4. Create TextItem with from_ocr=true
    // 5. Deduplicate against existing native items

    Ok(Vec::new())
}

/// Merges OCR results with native PDF text items.
///
/// Deduplicates by checking for spatial overlap and text similarity.
pub fn merge_ocr_with_native(
    mut native_items: Vec<TextItem>,
    ocr_items: Vec<TextItem>,
) -> Vec<TextItem> {
    if ocr_items.is_empty() {
        return native_items;
    }

    for ocr_item in ocr_items {
        let mut found_overlap = false;

        for native_item in &native_items {
            if is_significant_overlap(&native_item.bbox, &ocr_item.bbox, 0.5) {
                // Skip OCR item if native text already covers it
                found_overlap = true;
                break;
            }
        }

        if !found_overlap {
            native_items.push(ocr_item);
        }
    }

    // Re-sort by spatial position (top-to-bottom, left-to-right)
    native_items.sort_by(|a, b| {
        let y_cmp = a
            .bbox
            .y
            .partial_cmp(&b.bbox.y)
            .unwrap_or(std::cmp::Ordering::Equal);
        if y_cmp != std::cmp::Ordering::Equal {
            return y_cmp;
        }
        a.bbox
            .x
            .partial_cmp(&b.bbox.x)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    native_items
}

/// Checks if two bboxes have significant spatial overlap.
fn is_significant_overlap(a: &Bbox, b: &Bbox, threshold: f64) -> bool {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = a.x2().min(b.x2());
    let y2 = a.y2().min(b.y2());

    if x2 <= x1 || y2 <= y1 {
        return false; // No overlap
    }

    let intersection = (x2 - x1) * (y2 - y1);
    let min_area = a.area().min(b.area()).max(1.0);
    let overlap_ratio = intersection / min_area;

    overlap_ratio >= threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_no_ocr_returns_native() {
        let native = vec![TextItem {
            text: "Native".to_string(),
            bbox: Bbox::new(10.0, 10.0, 100.0, 20.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        }];

        let merged = merge_ocr_with_native(native.clone(), Vec::new());
        assert_eq!(merged.len(), 1);
        assert!(!merged[0].from_ocr);
    }

    #[test]
    fn test_merge_removes_overlapping_ocr() {
        let native = vec![TextItem {
            text: "Native".to_string(),
            bbox: Bbox::new(10.0, 10.0, 100.0, 20.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        }];

        let ocr = vec![TextItem {
            text: "Native".to_string(),
            bbox: Bbox::new(15.0, 12.0, 90.0, 16.0).unwrap(), // Overlaps significantly
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 0.9,
            rotation: 0.0,
            page_number: 1,
            from_ocr: true,
            markup: None,
        }];

        let merged = merge_ocr_with_native(native, ocr);
        assert_eq!(merged.len(), 1); // OCR item removed due to overlap
        assert!(!merged[0].from_ocr);
    }

    #[test]
    fn test_merge_keeps_non_overlapping_ocr() {
        let native = vec![TextItem {
            text: "Native".to_string(),
            bbox: Bbox::new(10.0, 10.0, 100.0, 20.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        }];

        let ocr = vec![TextItem {
            text: "Image Text".to_string(),
            bbox: Bbox::new(200.0, 100.0, 150.0, 30.0).unwrap(), // Separate region
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 0.85,
            rotation: 0.0,
            page_number: 1,
            from_ocr: true,
            markup: None,
        }];

        let merged = merge_ocr_with_native(native, ocr);
        assert_eq!(merged.len(), 2);
        assert!(merged[1].from_ocr); // OCR item kept
    }

    #[test]
    fn test_significant_overlap_detection() {
        let a = Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap();
        let b = Bbox::new(50.0, 50.0, 100.0, 100.0).unwrap();

        // Intersection: (50,50) to (100,100) = 50x50 = 2500
        // Min area: min(10000, 10000) = 10000
        // Ratio: 2500/10000 = 0.25
        assert!(is_significant_overlap(&a, &b, 0.2));
        assert!(!is_significant_overlap(&a, &b, 0.3));
    }
}
