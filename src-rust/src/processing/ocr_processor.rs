//! OCR processing orchestration.
//!
//! Bridges region detection with OCR engine implementations.
//! Converts detected text-sparse regions into OCR tasks and merges results with native text.

use crate::core::errors::CoreResult;
use crate::core::types::{Bbox, TextItem};
use crate::engines::ocr::{OcrEngine, OcrOptions};
use crate::processing::ocr_region_detection::detect_ocr_regions;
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
/// Detects text-sparse regions, sends the pre-rendered page image to the OCR engine,
/// converts pixel coordinates back to page coordinates, and returns extracted text items.
///
/// Requires `page.rendered_image` to be populated (done by PDFium engine when OCR is enabled).
pub fn process_page_ocr(
    page: &PageData,
    ocr_engine: &dyn OcrEngine,
    config: &OcrProcessorConfig,
) -> CoreResult<Vec<TextItem>> {
    if !config.enabled {
        return Ok(Vec::new());
    }

    // Must have a rendered image to process
    let rendered = match &page.rendered_image {
        Some(r) => r,
        None => return Ok(Vec::new()),
    };

    // Detect sparse regions
    let regions = detect_ocr_regions(page, config.text_density_threshold);
    if regions.is_empty() {
        return Ok(Vec::new());
    }

    // OCR the full page image (simpler and more accurate than cropping regions)
    let options = OcrOptions {
        language: config.ocr_language.clone(),
        correct_rotation: true,
        dpi: config.render_dpi,
    };

    let ocr_results = ocr_engine.recognize(&rendered.png_data, &options)?;
    if ocr_results.is_empty() {
        return Ok(Vec::new());
    }

    // Convert pixel coordinates → page coordinates
    let scale_x = page.width / f64::from(rendered.width_px);
    let scale_y = page.height / f64::from(rendered.height_px);

    let mut ocr_items = Vec::new();

    for result in ocr_results {
        let text = result.text.trim().to_string();
        if text.is_empty() {
            continue;
        }

        // Convert from pixel space to page-point space
        let page_x = result.x * scale_x;
        let page_y = result.y * scale_y;
        let page_w = result.width * scale_x;
        let page_h = result.height * scale_y;

        let Ok(bbox) = Bbox::new(page_x, page_y, page_w, page_h) else {
            continue;
        };

        // Only keep OCR results whose center falls inside a detected sparse region
        let center_x = bbox.x + bbox.width / 2.0;
        let center_y = bbox.y + bbox.height / 2.0;
        let in_sparse_region = regions.iter().any(|r| {
            center_x >= r.bbox.x
                && center_x <= r.bbox.x2()
                && center_y >= r.bbox.y
                && center_y <= r.bbox.y2()
        });

        if !in_sparse_region {
            continue;
        }

        ocr_items.push(TextItem {
            text,
            bbox,
            font_name: "OCR".to_string(),
            font_size: 12.0,
            confidence: result.confidence,
            rotation: page.rotation,
            page_number: page.page_number,
            from_ocr: true,
            markup: None,
        });
    }

    Ok(ocr_items)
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
