//! Bounding box construction and OCR filtering.
//!
//! This module implements the `BboxBuilder` trait for constructing projection text boxes
//! from page data and filtering OCR results to avoid duplicates. Ported from `src/processing/bbox.ts`.
//!
//! # Key Operations
//!
//! 1. **Image Filtering**: Removes images that shouldn't be OCR'd:
//!    - Generated images (type starts with `g_` or `pattern_`)
//!    - Layout images (type contains `layout_`)
//!    - Images outside viewport bounds
//!    - Too-small images (below MIN_IMAGE_DIMENSION or MIN_IMAGE_AREA)
//!    - Images rendering below MIN_RENDERED_DIMENSION or MIN_RENDERED_AREA
//!    - Limits to MAX_IMAGES_PER_PAGE (keeps largest)
//!
//! 2. **Overlap Detection**: Filters OCR blocks that overlap with:
//!    - Native PDF text (by position using threshold)
//!    - Existing text content (case-insensitive string matching)
//!
//! 3. **Text Box Building**: Combines native PDF text and filtered OCR results
//!    into a unified list of projection text boxes for grid projection
//!
//! # Thresholds
//! - OCR_CONFIDENCE_THRESHOLD: 0.1 (10% minimum confidence)
//! - OCR_OVERLAP_THRESHOLD: 0.5 (50% overlap to consider duplicate)
//! - MAX_IMAGES_PER_PAGE: 10 (limit to prevent excessive OCR)
//! - MIN_IMAGE_DIMENSION: 12 pixels
//! - MIN_IMAGE_AREA: 200 pixels²
//! - MIN_RENDERED_DIMENSION: 6 pixels
//! - MIN_RENDERED_AREA: 200 pixels²
//!
//! # AGENTS.md Reference
//!
//! Maps to TypeScript `bbox.ts` which prepares text boxes for grid projection
//! and performs selective OCR on images where text extraction failed.

use crate::core::types::{Bbox, ImageData, ProcessingConfig, ProjectionTextBox, TextItem};
use crate::processing::traits::{BboxBuilder, ProcessingResult};

// OCR confidence threshold (0.1 = 10% minimum)
const OCR_CONFIDENCE_THRESHOLD: f64 = 0.1;

// Overlap ratio threshold (0.5 = 50%)
const OCR_OVERLAP_THRESHOLD: f64 = 0.5;

// Maximum images per page to process for OCR
const MAX_IMAGES_PER_PAGE: usize = 10;

// Minimum raw image dimensions
const MIN_IMAGE_DIMENSION: f64 = 12.0;
const MIN_IMAGE_AREA: f64 = 200.0;

// Minimum rendered image dimensions
const MIN_RENDERED_DIMENSION: f64 = 6.0;
const MIN_RENDERED_AREA: f64 = 200.0;

/// Default implementation of bounding box operations.
#[derive(Debug, Default, Clone)]
pub struct BboxBuilderImpl;

impl BboxBuilderImpl {
    /// Creates a new bbox builder instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Calculates the overlap area between two bounding boxes.
    fn get_overlap_area(box1_x: f64, box1_y: f64, box1_w: f64, box1_h: f64,
                        box2_x: f64, box2_y: f64, box2_w: f64, box2_h: f64) -> f64 {
        let left = box1_x.max(box2_x);
        let right = (box1_x + box1_w).min(box2_x + box2_w);
        let top = box1_y.max(box2_y);
        let bottom = (box1_y + box1_h).min(box2_y + box2_h);

        if left >= right || top >= bottom {
            return 0.0;
        }

        (right - left) * (bottom - top)
    }
}

impl BboxBuilder for BboxBuilderImpl {
    fn build_bbox(
        &self,
        page_data: &crate::processing::traits::PageData,
        config: &ProcessingConfig,
    ) -> ProcessingResult<Vec<ProjectionTextBox>> {
        let mut boxes = Vec::new();

        // Process all extracted text items from PDF
        for item in &page_data.text_items {
            let bbox = ProjectionTextBox {
                base: item.clone(),
                snap: None,
                left_anchor: None,
                right_anchor: None,
                center_anchor: None,
                is_dup: false,
                from_ocr: false,
                column_index: None,
                line_index: None,
            };
            boxes.push(bbox);
        }

        // Process OCR data if enabled and images are present
        if config.ocr_enabled && !page_data.images.is_empty() {
            // Filter images suitable for OCR
            let images_to_process = self.filter_images_for_ocr(
                &page_data.images,
                page_data.width,
                page_data.height,
            );

            // Collect existing text content for deduplication
            let existing_text: std::collections::HashSet<String> = page_data
                .text_items
                .iter()
                .map(|item| item.text.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();

            // Process each image
            for image in images_to_process {
                // Get OCR results from the image
                if !image.ocr_applied || image.ocr_results.is_empty() {
                    continue;
                }

                // Filter OCR results by confidence
                for ocr_item in &image.ocr_results {
                    if ocr_item.confidence < OCR_CONFIDENCE_THRESHOLD {
                        continue;
                    }

                    // Check for content-based duplicates
                    let ocr_text = ocr_item.text.trim().to_lowercase();
                    if ocr_text.is_empty() || existing_text.contains(&ocr_text) {
                        continue;
                    }

                    // Check for spatial overlap with existing text
                    let mut has_significant_overlap = false;
                    let ocr_area = ocr_item.bbox.width * ocr_item.bbox.height;

                    if ocr_area > 0.0 {
                        for existing_item in &page_data.text_items {
                            let overlap = Self::get_overlap_area(
                                ocr_item.bbox.x,
                                ocr_item.bbox.y,
                                ocr_item.bbox.width,
                                ocr_item.bbox.height,
                                existing_item.bbox.x,
                                existing_item.bbox.y,
                                existing_item.bbox.width,
                                existing_item.bbox.height,
                            );

                            if overlap > 0.0 {
                                // Check if overlap is significant
                                let overlap_ratio = overlap / ocr_area;
                                if overlap_ratio >= OCR_OVERLAP_THRESHOLD {
                                    has_significant_overlap = true;
                                    break;
                                }

                                let existing_area = existing_item.bbox.width * existing_item.bbox.height;
                                if existing_area > 0.0 && overlap / existing_area >= OCR_OVERLAP_THRESHOLD {
                                    has_significant_overlap = true;
                                    break;
                                }
                            }
                        }
                    }

                    if has_significant_overlap {
                        continue;
                    }

                    // Create TextItem from OCR data
                    let ocr_text_item = TextItem {
                        text: ocr_item.text.clone(),
                        bbox: ocr_item.bbox.clone(),
                        font_name: "OCR".to_string(),
                        font_size: 0.0,
                        confidence: ocr_item.confidence,
                        rotation: 0.0,
                        page_number: page_data.page_number,
                        from_ocr: true,
                        markup: None,
                    };

                    // Add OCR box if it passes all filters
                    let bbox = ProjectionTextBox {
                        base: ocr_text_item,
                        snap: None,
                        left_anchor: None,
                        right_anchor: None,
                        center_anchor: None,
                        is_dup: false,
                        from_ocr: true,
                        column_index: None,
                        line_index: None,
                    };
                    boxes.push(bbox);
                }
            }
        }

        Ok(boxes)
    }

    fn filter_images_for_ocr(
        &self,
        images: &[ImageData],
        page_width: f64,
        page_height: f64,
    ) -> Vec<ImageData> {
        let mut filtered: Vec<ImageData> = images
            .iter()
            .filter(|img| {
                // Skip generated/pattern images (they don't contain useful text)
                let format = &img.format.to_lowercase();
                if format.starts_with("g_") || format.starts_with("pattern_") {
                    return false;
                }

                // Skip layout images
                if format.contains("layout_") {
                    return false;
                }

                // Check if image is within page bounds
                if img.bbox.x + img.bbox.width < 0.0  // left of page
                    || img.bbox.y + img.bbox.height < 0.0  // above page
                    || img.bbox.x > page_width  // right of page
                    || img.bbox.y > page_height
                {
                    // below page
                    return false;
                }

                // Check raw image dimensions
                if img.bbox.width < MIN_IMAGE_DIMENSION
                    || img.bbox.height < MIN_IMAGE_DIMENSION
                    || (img.bbox.width * img.bbox.height) < MIN_IMAGE_AREA
                {
                    return false;
                }

                // Check rendered dimensions
                if img.bbox.width < MIN_RENDERED_DIMENSION
                    || img.bbox.height < MIN_RENDERED_DIMENSION
                    || (img.bbox.width * img.bbox.height) < MIN_RENDERED_AREA
                {
                    return false;
                }

                true
            })
            .cloned()
            .collect();

        // Limit to max images per page, keeping the largest ones
        if filtered.len() > MAX_IMAGES_PER_PAGE {
            filtered.sort_by(|a, b| {
                let area_a = a.bbox.width * a.bbox.height;
                let area_b = b.bbox.width * b.bbox.height;
                area_b.partial_cmp(&area_a).unwrap_or(std::cmp::Ordering::Equal)
            });
            filtered.truncate(MAX_IMAGES_PER_PAGE);
        }

        filtered
    }

    fn build_bounding_boxes(&self, text_items: &[TextItem]) -> Vec<Bbox> {
        text_items
            .iter()
            .filter(|item| !item.text.trim().is_empty())
            .filter_map(|item| {
                Bbox::new(
                    item.bbox.x,
                    item.bbox.y,
                    item.bbox.width,
                    item.bbox.height,
                )
                .ok()
            })
            .collect()
    }

    fn is_ocr_duplicate(
        &self,
        ocr_bbox: &Bbox,
        existing_boxes: &[ProjectionTextBox],
        threshold: f64,
    ) -> bool {
        let ocr_area = ocr_bbox.width * ocr_bbox.height;

        if ocr_area <= 0.0 {
            return true;
        }

        for existing in existing_boxes {
            let existing_bbox = &existing.base.bbox;
            let overlap = Self::get_overlap_area(
                ocr_bbox.x,
                ocr_bbox.y,
                ocr_bbox.width,
                ocr_bbox.height,
                existing_bbox.x,
                existing_bbox.y,
                existing_bbox.width,
                existing_bbox.height,
            );

            if overlap > 0.0 {
                let overlap_ratio = overlap / ocr_area;
                if overlap_ratio >= threshold {
                    return true;
                }

                let existing_area = existing_bbox.width * existing_bbox.height;
                if existing_area > 0.0 && overlap / existing_area >= threshold {
                    return true;
                }
            }
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_image(x: f64, y: f64, w: f64, h: f64) -> ImageData {
        ImageData {
            bbox: Bbox::new(x, y, w, h).unwrap(),
            data: "test".to_string(),
            format: "png".to_string(),
            ocr_applied: false,
            ocr_results: vec![],
        }
    }

    fn create_test_text_item(x: f64, y: f64, w: f64, h: f64, text: &str) -> TextItem {
        TextItem {
            text: text.to_string(),
            bbox: Bbox::new(x, y, w, h).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        }
    }

    #[test]
    fn test_get_overlap_area_no_overlap() {
        let area = BboxBuilderImpl::get_overlap_area(0.0, 0.0, 10.0, 10.0, 20.0, 20.0, 10.0, 10.0);
        assert_eq!(area, 0.0);
    }

    #[test]
    fn test_get_overlap_area_partial_overlap() {
        let area = BboxBuilderImpl::get_overlap_area(0.0, 0.0, 10.0, 10.0, 5.0, 5.0, 10.0, 10.0);
        assert_eq!(area, 25.0); // 5x5 overlap
    }

    #[test]
    fn test_get_overlap_area_complete_overlap() {
        let area = BboxBuilderImpl::get_overlap_area(0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 10.0);
        assert_eq!(area, 100.0); // Full overlap
    }

    #[test]
    fn test_filter_images_for_ocr_empty() {
        let builder = BboxBuilderImpl::new();
        let filtered = builder.filter_images_for_ocr(&[], 100.0, 100.0);
        assert!(filtered.is_empty());
    }

    #[test]
    fn test_filter_images_for_ocr_valid_image() {
        let builder = BboxBuilderImpl::new();
        let image = create_test_image(10.0, 10.0, 100.0, 100.0);

        let filtered = builder.filter_images_for_ocr(&[image], 200.0, 200.0);
        assert_eq!(filtered.len(), 1);
    }

    #[test]
    fn test_filter_images_for_ocr_outside_bounds() {
        let builder = BboxBuilderImpl::new();
        let image = create_test_image(200.0, 200.0, 50.0, 50.0); // Outside 100x100 page

        let filtered = builder.filter_images_for_ocr(&[image], 100.0, 100.0);
        assert!(filtered.is_empty());
    }

    #[test]
    fn test_filter_images_for_ocr_too_small() {
        let builder = BboxBuilderImpl::new();
        let image = create_test_image(10.0, 10.0, 5.0, 5.0); // Too small

        let filtered = builder.filter_images_for_ocr(&[image], 100.0, 100.0);
        assert!(filtered.is_empty());
    }

    #[test]
    fn test_filter_images_for_ocr_too_small_area() {
        let builder = BboxBuilderImpl::new();
        let image = create_test_image(10.0, 10.0, 10.0, 10.0); // Area = 100, below MIN_IMAGE_AREA

        let filtered = builder.filter_images_for_ocr(&[image], 100.0, 100.0);
        assert!(filtered.is_empty());
    }

    #[test]
    fn test_filter_images_for_ocr_max_images_per_page() {
        let builder = BboxBuilderImpl::new();
        let mut images = Vec::new();

        // Create 15 large images
        for i in 0..15 {
            let x = (i % 5) as f64 * 20.0;
            let y = (i / 5) as f64 * 20.0;
            let size = 50.0 + (i as f64); // Varying sizes so sorting works
            images.push(create_test_image(x, y, size, size));
        }

        let filtered = builder.filter_images_for_ocr(&images, 200.0, 200.0);
        assert_eq!(filtered.len(), MAX_IMAGES_PER_PAGE);
    }

    #[test]
    fn test_build_bounding_boxes_empty() {
        let builder = BboxBuilderImpl::new();
        let bboxes = builder.build_bounding_boxes(&[]);
        assert!(bboxes.is_empty());
    }

    #[test]
    fn test_build_bounding_boxes_single_item() {
        let builder = BboxBuilderImpl::new();
        let item = create_test_text_item(10.0, 20.0, 50.0, 30.0, "test");

        let bboxes = builder.build_bounding_boxes(&[item]);
        assert_eq!(bboxes.len(), 1);
        assert_eq!(bboxes[0].x, 10.0);
        assert_eq!(bboxes[0].y, 20.0);
        assert_eq!(bboxes[0].width, 50.0);
        assert_eq!(bboxes[0].height, 30.0);
    }

    #[test]
    fn test_build_bounding_boxes_skip_empty_text() {
        let builder = BboxBuilderImpl::new();
        let items = vec![
            create_test_text_item(10.0, 20.0, 50.0, 30.0, "text"),
            create_test_text_item(70.0, 20.0, 50.0, 30.0, "   "), // Empty after trim
        ];

        let bboxes = builder.build_bounding_boxes(&items);
        assert_eq!(bboxes.len(), 1); // Only first item
    }

    fn create_projection_text_box(x: f64, y: f64, w: f64, h: f64, text: &str, from_ocr: bool) -> ProjectionTextBox {
        ProjectionTextBox {
            base: create_test_text_item(x, y, w, h, text),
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

    #[test]
    fn test_is_ocr_duplicate_no_overlap() {
        let builder = BboxBuilderImpl::new();
        let ocr_bbox = Bbox::new(0.0, 0.0, 10.0, 10.0).unwrap();
        let existing = vec![create_projection_text_box(20.0, 20.0, 10.0, 10.0, "test", false)];

        let is_dup = builder.is_ocr_duplicate(&ocr_bbox, &existing, 0.5);
        assert!(!is_dup);
    }

    #[test]
    fn test_is_ocr_duplicate_significant_overlap() {
        let builder = BboxBuilderImpl::new();
        let ocr_bbox = Bbox::new(0.0, 0.0, 10.0, 10.0).unwrap();
        let existing = vec![create_projection_text_box(5.0, 5.0, 10.0, 10.0, "test", false)];

        let is_dup = builder.is_ocr_duplicate(&ocr_bbox, &existing, 0.25);
        assert!(is_dup);
    }

    #[test]
    fn test_is_ocr_duplicate_empty_ocr_bbox() {
        let builder = BboxBuilderImpl::new();
        let ocr_bbox = Bbox::new(0.0, 0.0, 0.0, 0.0).unwrap();
        let existing = vec![];

        let is_dup = builder.is_ocr_duplicate(&ocr_bbox, &existing, 0.5);
        assert!(is_dup);
    }
}
