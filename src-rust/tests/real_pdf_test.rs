//! Integration test with a real PDF document.
//!
//! Uses the sample PDF in docs/ to validate end-to-end parsing.

use liteparse_rust::{LiteParse, ProcessingConfig};
use liteparse_rust::output::{format_json, format_text};

const SAMPLE_PDF: &str =
    "/Volumes/Backup/Projects/src/heyzify/tools/liteparse/src-rust/docs/01-Dummie-VEC-jul_ago 20252.pdf";

#[test]
fn test_real_pdf_parse() {
    let parser = LiteParse::new(ProcessingConfig::default());
    let result = parser.parse(SAMPLE_PDF);

    assert!(result.is_ok(), "Failed to parse real PDF: {:?}", result.err());

    let doc = result.unwrap();

    println!("\n=== Real PDF Parse Results ===");
    println!("  Title: {:?}", doc.metadata.title);
    println!("  Author: {:?}", doc.metadata.author);
    println!("  Pages: {}", doc.metadata.page_count);
    println!("  Parse time: {:.2}ms", doc.stats.parse_time_ms);
    println!("  Total time: {:.2}ms", doc.stats.total_time_ms);
    println!("  Text items: {}", doc.stats.text_items_count);

    assert!(doc.pages.len() > 0, "Expected at least one page");
    assert!(doc.metadata.page_count > 0);

    for (i, page) in doc.pages.iter().enumerate() {
        let text_preview = page.text.lines().next().unwrap_or("(empty)");
        println!(
            "  Page {}: {}x{}, {} text items, preview: {}",
            i + 1,
            page.width,
            page.height,
            page.text_items.len(),
            text_preview
        );
    }
}

#[test]
fn test_real_pdf_json_output() {
    let parser = LiteParse::new(ProcessingConfig::default());
    let doc = parser.parse(SAMPLE_PDF).unwrap();
    let json = format_json(&doc).unwrap();

    assert!(json.len() > 100, "JSON output too short");
    assert!(json.contains("\"pages\""));
    assert!(json.contains("\"page_count\""));

    println!("\n  JSON output size: {} bytes", json.len());
}

#[test]
fn test_real_pdf_text_output() {
    let parser = LiteParse::new(ProcessingConfig::default());
    let doc = parser.parse(SAMPLE_PDF).unwrap();
    let text = format_text(&doc);

    println!("\n=== Text Output (first 500 chars) ===");
    let preview: String = text.chars().take(500).collect();
    println!("{preview}");
    println!("  ... total text length: {} chars", text.len());
}

#[test]
fn test_real_pdf_target_pages() {
    let parser_all = LiteParse::new(ProcessingConfig::default());
    let doc_all = parser_all.parse(SAMPLE_PDF).unwrap();
    let total = doc_all.metadata.page_count;

    if total >= 3 {
        let config = ProcessingConfig {
            target_pages: Some("1-3".to_string()),
            ..ProcessingConfig::default()
        };
        let parser = LiteParse::new(config);
        let doc = parser.parse(SAMPLE_PDF).unwrap();

        assert_eq!(doc.pages.len(), 3);
        assert_eq!(doc.pages[0].page_number, 1);
        assert_eq!(doc.pages[2].page_number, 3);
    }
}

#[test]
fn test_real_pdf_max_pages() {
    let config = ProcessingConfig {
        max_pages: 1,
        ..ProcessingConfig::default()
    };
    let parser = LiteParse::new(config);
    let doc = parser.parse(SAMPLE_PDF).unwrap();

    assert_eq!(doc.pages.len(), 1);
    assert_eq!(doc.pages[0].page_number, 1);
}
