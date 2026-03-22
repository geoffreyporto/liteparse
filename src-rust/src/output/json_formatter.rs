//! JSON output formatter.
//!
//! Serializes `ParsedDocument` into structured JSON output compatible
//! with the TypeScript version's `buildJSON`/`formatJSON` functions.

use crate::core::errors::CoreResult;
use crate::core::types::ParsedDocument;

/// Formats a parsed document as a pretty-printed JSON string.
///
/// Uses 2-space indentation to match the TypeScript output format.
pub fn format_json(document: &ParsedDocument) -> CoreResult<String> {
    Ok(serde_json::to_string_pretty(document)?)
}

/// Formats a parsed document as a compact JSON string (no whitespace).
pub fn format_json_compact(document: &ParsedDocument) -> CoreResult<String> {
    Ok(serde_json::to_string(document)?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::core::types::{
        DocumentMetadata, ParsedPage, ProcessingConfig, ProcessingStats, TextItem,
    };

    fn sample_document() -> ParsedDocument {
        let mut page = ParsedPage::new(1, 612.0, 792.0);
        page.text = "Hello World\nSecond line".to_string();
        page.text_items.push(TextItem {
            text: "Hello World".to_string(),
            bbox: crate::core::types::Bbox::new(50.0, 50.0, 100.0, 14.0).unwrap(),
            font_name: "Helvetica".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        });

        ParsedDocument {
            metadata: DocumentMetadata {
                title: Some("Test Document".to_string()),
                author: Some("Test Author".to_string()),
                page_count: 1,
                ..DocumentMetadata::default()
            },
            pages: vec![page],
            config: ProcessingConfig::default(),
            stats: ProcessingStats::default(),
        }
    }

    #[test]
    fn test_format_json_pretty() {
        let doc = sample_document();
        let json = format_json(&doc).unwrap();
        assert!(json.contains("\"title\": \"Test Document\""));
        assert!(json.contains("\"Hello World\""));
        assert!(json.contains('\n')); // Pretty-printed
    }

    #[test]
    fn test_format_json_compact() {
        let doc = sample_document();
        let json = format_json_compact(&doc).unwrap();
        assert!(!json.contains('\n')); // No newlines in compact
        assert!(json.contains("\"title\":\"Test Document\""));
    }

    #[test]
    fn test_format_json_roundtrip() {
        let doc = sample_document();
        let json = format_json(&doc).unwrap();
        let parsed: ParsedDocument = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.metadata.title, doc.metadata.title);
        assert_eq!(parsed.pages.len(), 1);
        assert_eq!(parsed.pages[0].text_items.len(), 1);
    }

    #[test]
    fn test_format_json_empty_document() {
        let doc = ParsedDocument {
            metadata: DocumentMetadata::default(),
            pages: vec![],
            config: ProcessingConfig::default(),
            stats: ProcessingStats::default(),
        };
        let json = format_json(&doc).unwrap();
        assert!(json.contains("\"pages\": []"));
    }

    #[test]
    fn test_format_json_multiple_pages() {
        let mut page1 = ParsedPage::new(1, 612.0, 792.0);
        page1.text = "Page 1 content".to_string();
        let mut page2 = ParsedPage::new(2, 612.0, 792.0);
        page2.text = "Page 2 content".to_string();

        let doc = ParsedDocument {
            metadata: DocumentMetadata {
                page_count: 2,
                ..DocumentMetadata::default()
            },
            pages: vec![page1, page2],
            config: ProcessingConfig::default(),
            stats: ProcessingStats::default(),
        };

        let json = format_json(&doc).unwrap();
        assert!(json.contains("Page 1 content"));
        assert!(json.contains("Page 2 content"));
    }

    #[test]
    fn test_format_json_contains_metadata() {
        let doc = sample_document();
        let json = format_json(&doc).unwrap();
        assert!(json.contains("\"author\": \"Test Author\""));
        assert!(json.contains("\"page_count\": 1"));
    }

    #[test]
    fn test_format_json_contains_text_items() {
        let doc = sample_document();
        let json = format_json(&doc).unwrap();
        assert!(json.contains("\"font_name\": \"Helvetica\""));
        assert!(json.contains("\"font_size\": 12.0"));
        assert!(json.contains("\"from_ocr\": false"));
    }
}
