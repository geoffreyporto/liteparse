//! OCR region detection — identify text-sparse areas in pages.
//!
//! Detects rectangular regions lacking native PDF text where OCR would be beneficial.
//! Used to apply selective OCR only to embedded images with text.

use crate::core::types::Bbox;
use crate::processing::traits::PageData;

/// Represents a text-sparse region requiring OCR processing.
#[derive(Debug, Clone)]
pub struct OcrRegion {
    /// Bounding box of the sparse region.
    pub bbox: Bbox,
    /// Estimated text density (0.0 = empty, 1.0 = full).
    pub text_density: f64,
}

/// Analyzes a page and returns regions where OCR should be applied.
///
/// Strategy:
/// 1. Divide page into grid cells (~50x50pt each)
/// 2. For each cell, calculate text coverage ratio
/// 3. Return cells with coverage < density_threshold (e.g., 0.15)
pub fn detect_ocr_regions(page: &PageData, density_threshold: f64) -> Vec<OcrRegion> {
    if page.text_items.is_empty() {
        // Entire page is text-sparse; return a single full-page region
        if let Ok(full_bbox) = Bbox::new(0.0, 0.0, page.width, page.height) {
            return vec![OcrRegion {
                bbox: full_bbox,
                text_density: 0.0,
            }];
        }
        return Vec::new();
    }

    let mut regions = Vec::new();

    // Grid cell size in points (approximately 50x50pt per cell on 150 DPI)
    const CELL_SIZE: f64 = 50.0;

    let cols = (page.width / CELL_SIZE).ceil() as usize;
    let rows = (page.height / CELL_SIZE).ceil() as usize;

    for row in 0..rows {
        for col in 0..cols {
            let x = col as f64 * CELL_SIZE;
            let y = row as f64 * CELL_SIZE;

            // Create cell bbox
            let Ok(cell_bbox) = Bbox::new(x, y, CELL_SIZE, CELL_SIZE) else {
                continue;
            };

            // Calculate text coverage in this cell using overlap ratio
            let mut cell_text_area = 0.0;
            let cell_area = cell_bbox.area();

            for item in &page.text_items {
                if cell_bbox.overlaps(&item.bbox) {
                    let overlap_ratio = cell_bbox.overlap_ratio(&item.bbox);
                    cell_text_area += overlap_ratio * cell_area;
                }
            }

            let density = if cell_area > 0.0 {
                cell_text_area / cell_area
            } else {
                0.0
            };

            // If density is below threshold, mark as needing OCR
            if density < density_threshold {
                regions.push(OcrRegion {
                    bbox: cell_bbox,
                    text_density: density,
                });
            }
        }
    }

    // Merge adjacent regions to reduce fragmentation
    merge_adjacent_regions(regions, CELL_SIZE)
}

/// Merges adjacent text-sparse regions to reduce OCR invocations.
fn merge_adjacent_regions(regions: Vec<OcrRegion>, cell_size: f64) -> Vec<OcrRegion> {
    if regions.is_empty() {
        return Vec::new();
    }

    // Simple greedy merge: adjacent regions (within 1 cell) become one larger region
    let mut merged: Vec<OcrRegion> = Vec::new();

    for region in regions {
        let mut found_adjacent = false;

        for existing in &mut merged {
            let dx = (region.bbox.x - existing.bbox.x).abs();
            let dy = (region.bbox.y - existing.bbox.y).abs();

            // Check if regions are adjacent or overlapping (within tolerance)
            if dx <= cell_size && dy <= cell_size {
                // Merge by expanding bounding box
                let new_x = existing.bbox.x.min(region.bbox.x);
                let new_y = existing.bbox.y.min(region.bbox.y);
                let new_x2 = existing.bbox.x2().max(region.bbox.x2());
                let new_y2 = existing.bbox.y2().max(region.bbox.y2());

                if let Ok(merged_bbox) =
                    Bbox::new(new_x, new_y, new_x2 - new_x, new_y2 - new_y)
                {
                    existing.bbox = merged_bbox;
                    existing.text_density = (existing.text_density + region.text_density) / 2.0;
                    found_adjacent = true;
                    break;
                }
            }
        }

        if !found_adjacent {
            merged.push(region);
        }
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::TextItem;

    #[test]
    fn test_empty_page_returns_full_region() {
        let page = PageData {
            page_number: 1,
            width: 612.0,
            height: 792.0,
            text_items: vec![],
            images: vec![],
            rotation: 0.0,
            rendered_image: None,
        };

        let regions = detect_ocr_regions(&page, 0.15);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].text_density, 0.0);
    }

    #[test]
    fn test_full_page_text_returns_no_regions() {
        // Create grid of text items covering most of the page (>85% density)
        let mut text_items = Vec::new();
        const CELL_SIZE: f64 = 50.0;
        const PAGE_WIDTH: f64 = 612.0;
        const PAGE_HEIGHT: f64 = 792.0;

        let cols = (PAGE_WIDTH / CELL_SIZE).ceil() as usize;
        let rows = (PAGE_HEIGHT / CELL_SIZE).ceil() as usize;

        // Add a text item in each cell
        for row in 0..rows {
            for col in 0..cols {
                let x = col as f64 * CELL_SIZE;
                let y = row as f64 * CELL_SIZE;
                text_items.push(TextItem {
                    text: format!("Cell {},{}", row, col),
                    bbox: Bbox::new(x + 2.0, y + 2.0, CELL_SIZE - 4.0, CELL_SIZE - 4.0)
                        .unwrap(),
                    font_name: "Arial".to_string(),
                    font_size: 12.0,
                    confidence: 1.0,
                    rotation: 0.0,
                    page_number: 1,
                    from_ocr: false,
                    markup: None,
                });
            }
        }

        let page = PageData {
            page_number: 1,
            width: PAGE_WIDTH,
            height: PAGE_HEIGHT,
            text_items,
            images: vec![],
            rotation: 0.0,
            rendered_image: None,
        };

        let regions = detect_ocr_regions(&page, 0.15);
        // With ~85% coverage (most cells filled), should return no regions
        assert!(regions.is_empty());
    }

    #[test]
    fn test_sparse_text_returns_regions() {
        // Single text item in corner; rest of page is sparse
        let sparse_text = TextItem {
            text: "Header".to_string(),
            bbox: Bbox::new(10.0, 10.0, 100.0, 20.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        };

        let page = PageData {
            page_number: 1,
            width: 612.0,
            height: 792.0,
            text_items: vec![sparse_text],
            images: vec![],
            rotation: 0.0,
            rendered_image: None,
        };

        let regions = detect_ocr_regions(&page, 0.15);
        // Most of the page should be detected as sparse
        assert!(!regions.is_empty());
    }
}
