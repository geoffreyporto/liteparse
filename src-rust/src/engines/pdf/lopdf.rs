//! Concrete PDF engine implementation using `lopdf`.
//!
//! Pure-Rust PDF parsing with text extraction and position tracking.
//! This engine reads PDF structure, extracts page dimensions, metadata,
//! and text content with approximate bounding boxes from content streams.
//!
//! # Limitations
//!
//! - Text positions are approximate (estimated from line index)
//! - No image rendering support (required for OCR, planned for Phase 4)
//! - Font metrics are estimated (exact widths require font table parsing)
//!
//! # AGENTS.md Reference
//!
//! Implements Key Design Decision #1: Engine Abstraction Pattern.
//! Can be swapped for a PDFium-based engine for higher fidelity.

use crate::core::errors::{CoreError, CoreResult};
use crate::core::types::{Bbox, DocumentMetadata, TextItem};
use super::interface::{PdfDocument, PdfEngine, PdfInput};
use crate::processing::traits::PageData;
use lopdf::content::Content;
use lopdf::Document;
use std::path::PathBuf;

/// Pure-Rust PDF engine backed by `lopdf`.
#[derive(Debug, Default, Clone)]
pub struct LopdfEngine;

impl LopdfEngine {
    /// Creates a new lopdf engine instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Parses a target pages string like "1-5,10,15-20" into a sorted Vec of page numbers.
    fn parse_target_pages(spec: &str, max_page: usize) -> CoreResult<Vec<usize>> {
        let mut pages = Vec::new();

        for part in spec.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }

            if let Some((start_str, end_str)) = part.split_once('-') {
                let start: usize = start_str.trim().parse().map_err(|_| {
                    CoreError::PdfParsing(format!("Invalid page range start: '{start_str}'"))
                })?;
                let end: usize = end_str.trim().parse().map_err(|_| {
                    CoreError::PdfParsing(format!("Invalid page range end: '{end_str}'"))
                })?;

                if start == 0 || end == 0 {
                    return Err(CoreError::PdfParsing(
                        "Page numbers are 1-indexed".to_string(),
                    ));
                }

                for page in start..=end.min(max_page) {
                    pages.push(page);
                }
            } else {
                let page: usize = part.parse().map_err(|_| {
                    CoreError::PdfParsing(format!("Invalid page number: '{part}'"))
                })?;

                if page == 0 {
                    return Err(CoreError::PdfParsing(
                        "Page numbers are 1-indexed".to_string(),
                    ));
                }

                if page <= max_page {
                    pages.push(page);
                }
            }
        }

        pages.sort_unstable();
        pages.dedup();
        Ok(pages)
    }
}

impl PdfEngine for LopdfEngine {
    fn name(&self) -> &str {
        "lopdf"
    }

    fn load_document(&self, input: &PdfInput) -> CoreResult<Box<dyn PdfDocument>> {
        let doc = match input {
            PdfInput::FilePath(path) => Document::load(path).map_err(|e| {
                CoreError::PdfParsing(format!(
                    "Failed to load PDF '{}': {e}",
                    path.display()
                ))
            })?,
            PdfInput::Bytes(bytes) => Document::load_mem(bytes).map_err(|e| {
                CoreError::PdfParsing(format!("Failed to parse PDF from bytes: {e}"))
            })?,
        };

        let num_pages = doc.get_pages().len();

        Ok(Box::new(LopdfDocument {
            doc,
            num_pages,
            source: match input {
                PdfInput::FilePath(p) => Some(p.clone()),
                PdfInput::Bytes(_) => None,
            },
        }))
    }
}

/// An open PDF document backed by lopdf.
struct LopdfDocument {
    /// The parsed PDF document.
    doc: Document,
    /// Cached page count.
    num_pages: usize,
    /// Source file path (if loaded from file).
    source: Option<PathBuf>,
}

impl PdfDocument for LopdfDocument {
    fn num_pages(&self) -> usize {
        self.num_pages
    }

    fn metadata(&self) -> DocumentMetadata {
        let mut metadata = DocumentMetadata {
            page_count: self.num_pages,
            ..DocumentMetadata::default()
        };

        if let Some(path) = &self.source {
            metadata.title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(String::from);
        }

        // Extract metadata from PDF info dictionary
        if let Ok(info) = self.doc.trailer.get(b"Info")
            && let Ok(info_ref) = info.as_reference()
            && let Ok(info_dict) = self.doc.get_dictionary(info_ref)
        {
            if let Ok(title) = info_dict.get(b"Title")
                && let Ok(title_str) = title.as_string()
            {
                metadata.title =
                    Some(String::from_utf8_lossy(title_str.as_bytes()).to_string());
            }
            if let Ok(author) = info_dict.get(b"Author")
                && let Ok(author_str) = author.as_string()
            {
                metadata.author =
                    Some(String::from_utf8_lossy(author_str.as_bytes()).to_string());
            }
        }

        metadata
    }

    fn extract_page(&self, page_num: usize) -> CoreResult<PageData> {
        let pages = self.doc.get_pages();
        let page_id = pages.get(&(page_num as u32)).ok_or_else(|| {
            CoreError::PdfParsing(format!(
                "Page {page_num} not found (document has {} pages)",
                self.num_pages
            ))
        })?;

        // Get page dimensions from MediaBox
        let (width, height) = self.get_page_dimensions(*page_id);

        // Get page rotation
        let rotation = self.get_page_rotation(*page_id);

        // Extract text items from the content stream
        let text_items = self.extract_text_items(page_num, width, height);

        Ok(PageData {
            page_number: page_num,
            width,
            height,
            text_items,
            images: vec![],
            rotation,
            rendered_image: None,
        })
    }

    fn extract_all_pages(
        &self,
        max_pages: Option<usize>,
        target_pages: Option<&str>,
    ) -> CoreResult<Vec<PageData>> {
        let page_numbers = if let Some(spec) = target_pages {
            LopdfEngine::parse_target_pages(spec, self.num_pages)?
        } else {
            let max = max_pages.unwrap_or(self.num_pages).min(self.num_pages);
            (1..=max).collect()
        };

        let mut result = Vec::with_capacity(page_numbers.len());
        for page_num in page_numbers {
            result.push(self.extract_page(page_num)?);
        }

        Ok(result)
    }
}

impl LopdfDocument {
    fn obj_as_f32(obj: &lopdf::Object) -> Option<f32> {
        obj.as_float()
            .ok()
            .or_else(|| obj.as_i64().ok().map(|v| v as f32))
    }

    fn decode_pdf_text(obj: &lopdf::Object) -> Option<String> {
        lopdf::decode_text_string(obj).ok().or_else(|| {
            obj.as_str()
                .ok()
                .map(|raw| String::from_utf8_lossy(raw).to_string())
        })
    }

    fn collect_tj_array_text(array_obj: &lopdf::Object) -> String {
        let Ok(arr) = array_obj.as_array() else {
            return String::new();
        };

        let mut out = String::new();
        for part in arr {
            if let Some(text) = Self::decode_pdf_text(part) {
                out.push_str(&text);
            }
        }
        out
    }

    /// Extracts a float value from a lopdf Object, returning f64.
    fn obj_as_f64(obj: &lopdf::Object) -> Option<f64> {
        // lopdf as_float returns f32; also try as_i64 for integer values
        obj.as_float()
            .map(f64::from)
            .ok()
            .or_else(|| obj.as_i64().ok().map(|v| v as f64))
    }

    /// Extracts page dimensions (width, height) from the MediaBox or CropBox.
    fn get_page_dimensions(&self, page_id: lopdf::ObjectId) -> (f64, f64) {
        let default_width = 612.0;
        let default_height = 792.0;

        let page_dict = match self.doc.get_dictionary(page_id) {
            Ok(dict) => dict,
            Err(_) => return (default_width, default_height),
        };

        // Try CropBox first, then MediaBox
        let media_box = page_dict
            .get(b"CropBox")
            .or_else(|_| page_dict.get(b"MediaBox"));

        match media_box {
            Ok(obj) => {
                if let Some(dims) = Self::extract_rect_from_obj(obj, &self.doc) {
                    return dims;
                }
                (default_width, default_height)
            }
            Err(_) => {
                // Walk up to parent for inherited MediaBox
                if let Ok(parent_ref) = page_dict.get(b"Parent")
                    && let Ok(parent_id) = parent_ref.as_reference()
                {
                    return self.get_page_dimensions(parent_id);
                }
                (default_width, default_height)
            }
        }
    }

    /// Extracts (width, height) from a PDF rectangle object (array of 4 numbers).
    fn extract_rect_from_obj(obj: &lopdf::Object, doc: &Document) -> Option<(f64, f64)> {
        // Direct array
        if let Ok(arr) = obj.as_array() {
            return Self::rect_from_array(arr);
        }
        // Indirect reference
        if let Ok(reference) = obj.as_reference()
            && let Ok(resolved) = doc.get_object(reference)
            && let Ok(arr) = resolved.as_array()
        {
            return Self::rect_from_array(arr);
        }
        None
    }

    /// Parses [x1, y1, x2, y2] array into (width, height).
    fn rect_from_array(arr: &[lopdf::Object]) -> Option<(f64, f64)> {
        if arr.len() < 4 {
            return None;
        }
        let x1 = Self::obj_as_f64(&arr[0]).unwrap_or(0.0);
        let y1 = Self::obj_as_f64(&arr[1]).unwrap_or(0.0);
        let x2 = Self::obj_as_f64(&arr[2]).unwrap_or(612.0);
        let y2 = Self::obj_as_f64(&arr[3]).unwrap_or(792.0);
        Some(((x2 - x1).abs(), (y2 - y1).abs()))
    }

    /// Extracts page rotation from the Rotate entry.
    fn get_page_rotation(&self, page_id: lopdf::ObjectId) -> f64 {
        let page_dict = match self.doc.get_dictionary(page_id) {
            Ok(dict) => dict,
            Err(_) => return 0.0,
        };

        match page_dict.get(b"Rotate") {
            Ok(obj) => Self::obj_as_f64(obj).unwrap_or(0.0),
            Err(_) => 0.0,
        }
    }

    /// Extracts text items from a page using lopdf's built-in text extraction.
    ///
    /// Uses estimated line positions since lopdf does not expose text matrices.
    /// Each extracted line becomes a TextItem with approximate bbox placement.
    fn extract_text_items(
        &self,
        page_num: usize,
        page_width: f64,
        page_height: f64,
    ) -> Vec<TextItem> {
        let pages = self.doc.get_pages();
        let Some(page_id) = pages.get(&(page_num as u32)) else {
            return Vec::new();
        };

        let Ok(content_data) = self.doc.get_page_content(*page_id) else {
            return Vec::new();
        };

        let Ok(content) = Content::decode(&content_data) else {
            return Vec::new();
        };

        let mut items = Vec::new();

        // Text state (simplified, but spatially meaningful)
        let mut x = 0.0_f64;
        let mut y = page_height;
        let mut font_size = 12.0_f64;
        let mut leading = font_size * 1.2;

        for op in &content.operations {
            match op.operator.as_str() {
                "BT" => {
                    x = 0.0;
                    y = page_height;
                }
                "Tf" => {
                    if let Some(size) = op.operands.get(1).and_then(Self::obj_as_f32) {
                        font_size = f64::from(size.max(1.0));
                        leading = font_size * 1.2;
                    }
                }
                "Td" => {
                    if let (Some(dx), Some(dy)) = (
                        op.operands.first().and_then(Self::obj_as_f32),
                        op.operands.get(1).and_then(Self::obj_as_f32),
                    ) {
                        x += f64::from(dx);
                        y += f64::from(dy);
                    }
                }
                "TD" => {
                    if let (Some(dx), Some(dy)) = (
                        op.operands.first().and_then(Self::obj_as_f32),
                        op.operands.get(1).and_then(Self::obj_as_f32),
                    ) {
                        x += f64::from(dx);
                        y += f64::from(dy);
                        leading = -f64::from(dy);
                    }
                }
                "Tm" => {
                    if let (Some(e), Some(f)) = (
                        op.operands.get(4).and_then(Self::obj_as_f32),
                        op.operands.get(5).and_then(Self::obj_as_f32),
                    ) {
                        x = f64::from(e);
                        y = f64::from(f);
                    }
                }
                "T*" => {
                    y -= leading;
                    x = 0.0;
                }
                "'" => {
                    y -= leading;
                    x = 0.0;
                    if let Some(raw) = op.operands.first().and_then(Self::decode_pdf_text) {
                        Self::push_text_item(
                            &mut items,
                            &raw,
                            page_num,
                            page_width,
                            page_height,
                            x,
                            y,
                            font_size,
                        );
                    }
                }
                "\"" => {
                    if let Some(raw) = op.operands.get(2).and_then(Self::decode_pdf_text) {
                        Self::push_text_item(
                            &mut items,
                            &raw,
                            page_num,
                            page_width,
                            page_height,
                            x,
                            y,
                            font_size,
                        );
                    }
                }
                "Tj" => {
                    if let Some(raw) = op.operands.first().and_then(Self::decode_pdf_text) {
                        Self::push_text_item(
                            &mut items,
                            &raw,
                            page_num,
                            page_width,
                            page_height,
                            x,
                            y,
                            font_size,
                        );
                    }
                }
                "TJ" => {
                    if let Some(first) = op.operands.first() {
                        let raw = Self::collect_tj_array_text(first);
                        Self::push_text_item(
                            &mut items,
                            &raw,
                            page_num,
                            page_width,
                            page_height,
                            x,
                            y,
                            font_size,
                        );
                    }
                }
                _ => {}
            }
        }

        if items.is_empty() {
            // Fallback to plain text extraction when operator-level parsing yields no items.
            let page_text = self.doc.extract_text(&[page_num as u32]).unwrap_or_default();
            let mut fallback_y = 40.0;
            for line in page_text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let text_width = (trimmed.len() as f64 * 6.0).min((page_width - 40.0).max(1.0));
                if let Ok(bbox) = Bbox::new(20.0, fallback_y, text_width, 12.0) {
                    items.push(TextItem {
                        text: trimmed.to_string(),
                        bbox,
                        font_name: "default".to_string(),
                        font_size: 12.0,
                        confidence: 1.0,
                        rotation: 0.0,
                        page_number: page_num,
                        from_ocr: false,
                        markup: None,
                    });
                }
                fallback_y += 14.0;
            }
        }

        items
    }

    fn push_text_item(
        items: &mut Vec<TextItem>,
        raw: &str,
        page_num: usize,
        page_width: f64,
        page_height: f64,
        x: f64,
        y_bottom_left: f64,
        font_size: f64,
    ) {
        let text = raw.replace('\u{0}', " ").trim().to_string();
        if text.is_empty() {
            return;
        }

        let safe_font_size = font_size.max(6.0);
        let est_char_width = (safe_font_size * 0.5).max(3.5);
        let width = (text.chars().count() as f64 * est_char_width).max(1.0);
        let height = (safe_font_size * 1.05).max(8.0);

        let top_left_y = page_height - y_bottom_left;
        let clamped_x = x.clamp(0.0, (page_width - 1.0).max(0.0));
        let clamped_y = top_left_y.clamp(0.0, (page_height - 1.0).max(0.0));

        if let Ok(bbox) = Bbox::new(clamped_x, clamped_y, width, height) {
            items.push(TextItem {
                text,
                bbox,
                font_name: "default".to_string(),
                font_size: safe_font_size,
                confidence: 1.0,
                rotation: 0.0,
                page_number: page_num,
                from_ocr: false,
                markup: None,
            });
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn test_lopdf_engine_name() {
        let engine = LopdfEngine::new();
        assert_eq!(engine.name(), "lopdf");
    }

    #[test]
    fn test_parse_target_pages_single() {
        let result = LopdfEngine::parse_target_pages("3", 10).unwrap();
        assert_eq!(result, vec![3]);
    }

    #[test]
    fn test_parse_target_pages_range() {
        let result = LopdfEngine::parse_target_pages("2-5", 10).unwrap();
        assert_eq!(result, vec![2, 3, 4, 5]);
    }

    #[test]
    fn test_parse_target_pages_mixed() {
        let result = LopdfEngine::parse_target_pages("1-3,7,9-10", 10).unwrap();
        assert_eq!(result, vec![1, 2, 3, 7, 9, 10]);
    }

    #[test]
    fn test_parse_target_pages_dedup() {
        let result = LopdfEngine::parse_target_pages("1,1,2,2-3", 10).unwrap();
        assert_eq!(result, vec![1, 2, 3]);
    }

    #[test]
    fn test_parse_target_pages_clamp_to_max() {
        let result = LopdfEngine::parse_target_pages("8-15", 10).unwrap();
        assert_eq!(result, vec![8, 9, 10]);
    }

    #[test]
    fn test_parse_target_pages_beyond_max() {
        let result = LopdfEngine::parse_target_pages("20", 10).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_target_pages_zero_page_error() {
        let result = LopdfEngine::parse_target_pages("0", 10);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_target_pages_invalid_format() {
        let result = LopdfEngine::parse_target_pages("abc", 10);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_target_pages_empty_parts() {
        let result = LopdfEngine::parse_target_pages("1,,3", 10).unwrap();
        assert_eq!(result, vec![1, 3]);
    }

    #[test]
    fn test_parse_target_pages_whitespace() {
        let result = LopdfEngine::parse_target_pages(" 1 - 3 , 5 ", 10).unwrap();
        assert_eq!(result, vec![1, 2, 3, 5]);
    }

    #[test]
    fn test_load_nonexistent_file() {
        let engine = LopdfEngine::new();
        let input = PdfInput::from_path("/nonexistent/file.pdf");
        let result = engine.load_document(&input);
        assert!(result.is_err());
    }

    #[test]
    fn test_load_invalid_bytes() {
        let engine = LopdfEngine::new();
        let input = PdfInput::from_bytes(b"not a pdf".to_vec());
        let result = engine.load_document(&input);
        assert!(result.is_err());
    }

    #[test]
    fn test_pdf_input_from_path() {
        let input = PdfInput::from_path("/tmp/test.pdf");
        match &input {
            PdfInput::FilePath(p) => assert_eq!(p.to_str(), Some("/tmp/test.pdf")),
            PdfInput::Bytes(_) => panic!("Expected FilePath variant"),
        }
    }

    #[test]
    fn test_pdf_input_from_bytes() {
        let data = vec![1, 2, 3];
        let input = PdfInput::from_bytes(data.clone());
        match &input {
            PdfInput::Bytes(b) => assert_eq!(*b, data),
            PdfInput::FilePath(_) => panic!("Expected Bytes variant"),
        }
    }
}
