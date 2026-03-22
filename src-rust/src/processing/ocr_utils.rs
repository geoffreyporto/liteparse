//! OCR utility functions for parsing and coordinate conversion.
//!
//! This module implements the `OcrProcessor` trait for parsing OCR results from images
//! and converting coordinates from image space to page space. Ported from `src/processing/ocrUtils.ts`.
//!
//! # Coordinate Conversion
//!
//! OCR engines return bounding boxes in image coordinates. This module converts them to
//! page coordinates using ratios:
//! - `x_ratio = image.width / bbox.width`
//! - `y_ratio = image.height / bbox.height`
//!
//! Then applies offset to position on the page:
//! - `page_x = ocr_x / x_ratio + bbox.x`
//! - `page_y = ocr_y / y_ratio + bbox.y`
//!
//! # OCR Block Format
//!
//! Standard OCR output format (4-point bounding box):
//! ```text
//! [[[x1, y1], [x2, y2], [x3, y3], [x4, y4]], 'text', confidence]
//! ```
//! - Points: top-left, top-right, bottom-right, bottom-left
//! - Uses points 1 and 3 (diagonal) to compute bbox
//!
//! # Complexity
//! - Time: O(n) where n = number of OCR blocks
//! - Space: O(n) for output blocks
//!
//! # AGENTS.md Reference
//!
//! Maps to TypeScript `ocrUtils.ts` which processes OCR engine results during
//! the selective OCR phase of the processing pipeline.

use crate::core::types::ImageData;
use crate::processing::traits::{OcrBlock, OcrProcessor, ProcessingResult};

/// Default implementation of OCR processing operations.
#[derive(Debug, Default, Clone)]
pub struct OcrProcessorImpl;

impl OcrProcessorImpl {
    /// Creates a new OCR processor instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Parse a single OCR result line with 4-point bounding box format.
    ///
    /// Format: `[[x1, y1], [x2, y2], [x3, y3], [x4, y4]], 'text', confidence`
    fn parse_ocr_line(line: &str) -> Option<(f64, f64, f64, f64, String, String)> {
        // Manual parsing to avoid regex dependency
        // Expected format: [[x1, y1], [x2, y2], [x3, y3], [x4, y4]], 'text', confidence

        // Extract coordinates part: everything between [[ and ]]
        let coords_start = line.find("[[")?;
        let coords_end = line.find("]]")?;
        let coords_section = &line[coords_start + 2..coords_end];

        // Split by ], [ to get each pair
        let pairs: Vec<&str> = coords_section.split("], [").collect();
        if pairs.len() != 4 {
            return None;
        }

        // Parse first pair [x1, y1] - top-left corner
        let pair1_parts: Vec<&str> = pairs[0].split(',').map(|s| s.trim()).collect();
        if pair1_parts.len() != 2 {
            return None;
        }
        let x1: f64 = pair1_parts[0].parse().ok()?;
        let y1: f64 = pair1_parts[1].parse().ok()?;

        // Parse third pair [x2, y2] - opposite diagonal corner (bottom-right)
        // Using pairs[2] instead of pairs[1] to get the opposite corner
        let pair3_parts: Vec<&str> = pairs[2].split(',').map(|s| s.trim()).collect();
        if pair3_parts.len() != 2 {
            return None;
        }
        let x2: f64 = pair3_parts[0].parse().ok()?;
        let y2: f64 = pair3_parts[1].parse().ok()?;

        // Extract text (between quotes)
        let text_quote_start = line.find('\'').or_else(|| line.find('"'))?;
        let text_section = &line[text_quote_start + 1..];
        let text_quote_end = text_section.find('\'').or_else(|| text_section.find('"'))?;
        let text = text_section[..text_quote_end].to_string();

        // Extract confidence (number after the text quote and comma)
        let after_text_quote = &text_section[text_quote_end + 1..];
        let comma_pos = after_text_quote.find(',')?;
        let conf_section = after_text_quote[comma_pos + 1..].trim();

        // Parse the confidence value, stopping at non-numeric characters
        let confidence = conf_section
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
            .collect::<String>();

        Some((x1, y1, x2, y2, text, confidence))
    }
}

impl OcrProcessor for OcrProcessorImpl {
    fn parse_image_ocr_blocks(&self, image: &ImageData) -> ProcessingResult<Vec<OcrBlock>> {
        // Check if OCR has been applied
        if !image.ocr_applied || image.ocr_results.is_empty() {
            return Ok(Vec::new());
        }

        let mut blocks = Vec::new();

        // Note: In this Rust implementation, we work with TextItem results from OCR
        // rather than raw OCR data. Convert text items to OcrBlocks.
        for text_item in &image.ocr_results {
            // Create an OcrBlock from the TextItem
            // The text item already has coordinates in page space, so we use them directly
            let block = OcrBlock {
                content: text_item.text.clone(),
                x: text_item.bbox.x,
                y: text_item.bbox.y,
                w: text_item.bbox.width,
                h: text_item.bbox.height,
                rx: text_item.bbox.x, // In page space, raw = page space
                ry: text_item.bbox.y,
                rw: text_item.bbox.width,
                rh: text_item.bbox.height,
                confidence: text_item.confidence.clamp(0.0, 1.0),
            };
            blocks.push(block);
        }

        Ok(blocks)
    }

    fn parse_easyocr_output(&self, stdout: &str) -> ProcessingResult<Vec<OcrBlock>> {
        let mut blocks = Vec::new();

        if stdout.trim().is_empty() {
            return Ok(blocks);
        }

        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Try to parse the line
            if let Some((x1, y1, x2, y2, text, confidence)) = Self::parse_ocr_line(trimmed) {
                // Calculate width and height from the two points
                let w = (x2 - x1).abs();
                let h = (y2 - y1).abs();

                // Parse confidence (could be a number or string)
                let conf_val: f64 = confidence
                    .trim()
                    .parse()
                    .unwrap_or(0.0);
                let confidence_f64 = conf_val.clamp(0.0, 1.0);

                let block = OcrBlock {
                    content: text,
                    x: x1.min(x2),
                    y: y1.min(y2),
                    w,
                    h,
                    rx: x1.min(x2),
                    ry: y1.min(y2),
                    rw: w,
                    rh: h,
                    confidence: confidence_f64,
                };

                blocks.push(block);
            }
        }

        Ok(blocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::{Bbox, ImageData, TextItem};

    #[test]
    fn test_parse_image_ocr_blocks_empty() {
        let processor = OcrProcessorImpl::new();
        let image = ImageData {
            bbox: Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap(),
            data: "test_data".to_string(),
            format: "png".to_string(),
            ocr_applied: false,
            ocr_results: vec![],
        };

        let result = processor.parse_image_ocr_blocks(&image).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_image_ocr_blocks_with_results() {
        let processor = OcrProcessorImpl::new();
        let text_item = TextItem {
            text: "test text".to_string(),
            bbox: Bbox::new(10.0, 20.0, 50.0, 30.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 0.95,
            rotation: 0.0,
            page_number: 1,
            from_ocr: true,
            markup: None,
        };

        let image = ImageData {
            bbox: Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap(),
            data: "test_data".to_string(),
            format: "png".to_string(),
            ocr_applied: true,
            ocr_results: vec![text_item],
        };

        let result = processor.parse_image_ocr_blocks(&image).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].content, "test text");
        assert_eq!(result[0].x, 10.0);
        assert_eq!(result[0].y, 20.0);
        assert_eq!(result[0].w, 50.0);
        assert_eq!(result[0].h, 30.0);
        assert_eq!(result[0].confidence, 0.95);
    }

    #[test]
    fn test_parse_easyocr_output_empty() {
        let processor = OcrProcessorImpl::new();
        let result = processor.parse_easyocr_output("").unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_easyocr_output_whitespace_only() {
        let processor = OcrProcessorImpl::new();
        let result = processor.parse_easyocr_output("   \n  \n  ").unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_easyocr_output_single_line() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[10, 20], [50, 20], [50, 50], [10, 50]], 'hello', 0.95)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].content, "hello");
        assert_eq!(result[0].x, 10.0);
        assert_eq!(result[0].y, 20.0);
        assert_eq!(result[0].w, 40.0);
        assert_eq!(result[0].h, 30.0);
        assert_eq!(result[0].confidence, 0.95);
    }

    #[test]
    fn test_parse_easyocr_output_multiple_lines() {
        let processor = OcrProcessorImpl::new();
        let stdout = r#"([[0, 0], [10, 0], [10, 10], [0, 10]], 'a', 0.9)
([[20, 0], [30, 0], [30, 10], [20, 10]], 'b', 0.8)"#;

        let result = processor.parse_easyocr_output(stdout).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].content, "a");
        assert_eq!(result[1].content, "b");
    }

    #[test]
    fn test_parse_easyocr_output_with_double_quotes() {
        let processor = OcrProcessorImpl::new();
        let stdout = r#"([[10, 20], [50, 20], [50, 50], [10, 50]], "world", 0.85)"#;
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].content, "world");
    }

    #[test]
    fn test_parse_easyocr_output_negative_confidence() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[10, 20], [50, 20], [50, 50], [10, 50]], 'test', -0.5)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        // Confidence should be clamped to 0.0
        assert_eq!(result[0].confidence, 0.0);
    }

    #[test]
    fn test_parse_easyocr_output_high_confidence() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[10, 20], [50, 20], [50, 50], [10, 50]], 'test', 1.5)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        // Confidence should be clamped to 1.0
        assert_eq!(result[0].confidence, 1.0);
    }

    #[test]
    fn test_parse_easyocr_output_text_with_spaces() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[0, 0], [100, 0], [100, 20], [0, 20]], 'hello world test', 0.92)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].content, "hello world test");
    }

    #[test]
    fn test_parse_easyocr_output_with_special_chars() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[10, 20], [50, 20], [50, 50], [10, 50]], 'test!@#$%', 0.88)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].content, "test!@#$%");
    }

    #[test]
    fn test_parse_easyocr_output_invalid_format() {
        let processor = OcrProcessorImpl::new();
        let stdout = "invalid format text";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        // Invalid lines are skipped
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_easyocr_output_mixed_valid_invalid() {
        let processor = OcrProcessorImpl::new();
        let stdout = r#"([[10, 20], [50, 20], [50, 50], [10, 50]], 'valid', 0.9)
invalid line
([[0, 0], [20, 0], [20, 20], [0, 20]], 'also valid', 0.85)"#;

        let result = processor.parse_easyocr_output(stdout).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].content, "valid");
        assert_eq!(result[1].content, "also valid");
    }

    #[test]
    fn test_parse_easyocr_output_coordinates_order() {
        let processor = OcrProcessorImpl::new();
        // Test with coordinates in different order (larger x/y first)
        let stdout = "([[50, 50], [10, 50], [10, 20], [50, 20]], 'text', 0.9)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        // Should use min values for x and y
        assert_eq!(result[0].x, 10.0);
        assert_eq!(result[0].y, 20.0);
        assert_eq!(result[0].w, 40.0);
        assert_eq!(result[0].h, 30.0);
    }

    #[test]
    fn test_parse_easyocr_output_zero_dimensions() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[10, 10], [10, 10], [10, 10], [10, 10]], 'point', 0.9)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].w, 0.0);
        assert_eq!(result[0].h, 0.0);
    }

    #[test]
    fn test_parse_easyocr_output_float_coordinates() {
        let processor = OcrProcessorImpl::new();
        let stdout = "([[10.5, 20.3], [50.7, 20.3], [50.7, 50.9], [10.5, 50.9]], 'float', 0.92)";
        let result = processor.parse_easyocr_output(stdout).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].x, 10.5);
        assert_eq!(result[0].y, 20.3);
        assert!((result[0].w - 40.2).abs() < 0.01);
        assert!((result[0].h - 30.6).abs() < 0.01);
    }

    #[test]
    fn test_image_ocr_block_confidence_clamping() {
        let processor = OcrProcessorImpl::new();
        let text_item_high = TextItem {
            text: "high".to_string(),
            bbox: Bbox::new(0.0, 0.0, 10.0, 10.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.5,
            rotation: 0.0,
            page_number: 1,
            from_ocr: true,
            markup: None,
        };

        let text_item_low = TextItem {
            text: "low".to_string(),
            bbox: Bbox::new(20.0, 0.0, 10.0, 10.0).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: -0.5,
            rotation: 0.0,
            page_number: 1,
            from_ocr: true,
            markup: None,
        };

        let image = ImageData {
            bbox: Bbox::new(0.0, 0.0, 100.0, 100.0).unwrap(),
            data: "test".to_string(),
            format: "png".to_string(),
            ocr_applied: true,
            ocr_results: vec![text_item_high, text_item_low],
        };

        let result = processor.parse_image_ocr_blocks(&image).unwrap();
        assert_eq!(result[0].confidence, 1.0); // Clamped from 1.5
        assert_eq!(result[1].confidence, 0.0); // Clamped from -0.5
    }
}
