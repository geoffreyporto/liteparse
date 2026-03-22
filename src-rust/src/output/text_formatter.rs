//! Plain text output formatter.
//!
//! Converts `ParsedDocument` into plain text with page headers,
//! matching the TypeScript `formatText`/`formatPageText` functions.

use crate::core::types::{ParsedDocument, ParsedPage};

/// Formats a parsed document as plain text with page headers.
///
/// Each page is separated by a "--- Page N ---" header line.
/// Single-page documents omit the header for cleaner output.
#[must_use]
pub fn format_text(document: &ParsedDocument) -> String {
    let pages = &document.pages;

    if pages.is_empty() {
        return String::new();
    }

    if pages.len() == 1 {
        return format_page_text(&pages[0]);
    }

    let mut output = String::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            output.push('\n');
        }
        output.push_str(&format!("--- Page {} ---\n", page.page_number));
        output.push_str(&format_page_text(page));
    }
    output
}

/// Formats a single page as plain text without a header.
#[must_use]
pub fn format_page_text(page: &ParsedPage) -> String {
    if page.text.is_empty() {
        // Fall back to joining text items if assembled text is empty
        page.text_items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        page.text.clone()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::core::types::{
        DocumentMetadata, ProcessingConfig, ProcessingStats, TextItem,
    };

    fn single_page_doc(text: &str) -> ParsedDocument {
        let mut page = ParsedPage::new(1, 612.0, 792.0);
        page.text = text.to_string();
        ParsedDocument {
            metadata: DocumentMetadata {
                page_count: 1,
                ..DocumentMetadata::default()
            },
            pages: vec![page],
            config: ProcessingConfig::default(),
            stats: ProcessingStats::default(),
        }
    }

    fn multi_page_doc() -> ParsedDocument {
        let mut page1 = ParsedPage::new(1, 612.0, 792.0);
        page1.text = "First page content".to_string();
        let mut page2 = ParsedPage::new(2, 612.0, 792.0);
        page2.text = "Second page content".to_string();
        let mut page3 = ParsedPage::new(3, 612.0, 792.0);
        page3.text = "Third page content".to_string();
        ParsedDocument {
            metadata: DocumentMetadata {
                page_count: 3,
                ..DocumentMetadata::default()
            },
            pages: vec![page1, page2, page3],
            config: ProcessingConfig::default(),
            stats: ProcessingStats::default(),
        }
    }

    #[test]
    fn test_format_text_single_page_no_header() {
        let doc = single_page_doc("Hello World");
        let text = format_text(&doc);
        assert_eq!(text, "Hello World");
        assert!(!text.contains("--- Page"));
    }

    #[test]
    fn test_format_text_multi_page_with_headers() {
        let doc = multi_page_doc();
        let text = format_text(&doc);
        assert!(text.contains("--- Page 1 ---"));
        assert!(text.contains("--- Page 2 ---"));
        assert!(text.contains("--- Page 3 ---"));
        assert!(text.contains("First page content"));
        assert!(text.contains("Second page content"));
        assert!(text.contains("Third page content"));
    }

    #[test]
    fn test_format_text_empty_document() {
        let doc = ParsedDocument {
            metadata: DocumentMetadata::default(),
            pages: vec![],
            config: ProcessingConfig::default(),
            stats: ProcessingStats::default(),
        };
        let text = format_text(&doc);
        assert!(text.is_empty());
    }

    #[test]
    fn test_format_page_text_with_assembled_text() {
        let mut page = ParsedPage::new(1, 612.0, 792.0);
        page.text = "Line 1\nLine 2\nLine 3".to_string();
        let text = format_page_text(&page);
        assert_eq!(text, "Line 1\nLine 2\nLine 3");
    }

    #[test]
    fn test_format_page_text_fallback_to_text_items() {
        let mut page = ParsedPage::new(1, 612.0, 792.0);
        // text is empty, so it should fall back to text_items
        page.text_items.push(TextItem {
            text: "Item A".to_string(),
            bbox: crate::core::types::Bbox::new(0.0, 0.0, 50.0, 14.0).unwrap(),
            font_name: "default".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        });
        page.text_items.push(TextItem {
            text: "Item B".to_string(),
            bbox: crate::core::types::Bbox::new(0.0, 20.0, 50.0, 14.0).unwrap(),
            font_name: "default".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        });

        let text = format_page_text(&page);
        assert_eq!(text, "Item A\nItem B");
    }

    #[test]
    fn test_format_text_preserves_page_order() {
        let doc = multi_page_doc();
        let text = format_text(&doc);
        let first_pos = text.find("First page").unwrap();
        let second_pos = text.find("Second page").unwrap();
        let third_pos = text.find("Third page").unwrap();
        assert!(first_pos < second_pos);
        assert!(second_pos < third_pos);
    }

    #[test]
    fn test_format_page_text_empty_page() {
        let page = ParsedPage::new(1, 612.0, 792.0);
        let text = format_page_text(&page);
        assert!(text.is_empty());
    }
}
