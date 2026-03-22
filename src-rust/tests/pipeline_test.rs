//! Integration tests for the full PDF parsing pipeline.
//!
//! Tests the end-to-end flow: PDF bytes → LiteParse → ParsedDocument → formatted output.

use liteparse_rust::{LiteParse, ProcessingConfig};
use liteparse_rust::output::{format_json, format_text};

/// Creates a minimal valid PDF with text content using lopdf.
fn create_test_pdf(text: &str) -> Vec<u8> {
    use lopdf::{Document, Object, Stream};
    use lopdf::dictionary;

    let mut doc = Document::with_version("1.4");

    // Font dictionary
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    // Resources dictionary
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    // Content stream with text
    let content = format!("BT /F1 12 Tf 50 700 Td ({text}) Tj ET");
    let content_stream = Stream::new(dictionary! {}, content.into_bytes());
    let content_id = doc.add_object(content_stream);

    // Page dictionary
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "MediaBox" => vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(612),
            Object::Integer(792),
        ],
        "Contents" => content_id,
        "Resources" => resources_id,
    });

    // Pages dictionary
    let pages_id = doc.add_object(dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => Object::Integer(1),
    });

    // Update page parent
    if let Ok(page) = doc.get_object_mut(page_id) {
        if let Ok(dict) = page.as_dict_mut() {
            dict.set("Parent", pages_id);
        }
    }

    // Catalog
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });

    doc.trailer.set("Root", catalog_id);

    let mut buf = Vec::new();
    doc.save_to(&mut buf).expect("Failed to generate test PDF");
    buf
}

/// Creates a multi-page test PDF.
fn create_multi_page_pdf(texts: &[&str]) -> Vec<u8> {
    use lopdf::{Document, Object, Stream};
    use lopdf::dictionary;

    let mut doc = Document::with_version("1.4");

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    let mut page_ids = Vec::new();

    for text in texts {
        let content = format!("BT /F1 12 Tf 50 700 Td ({text}) Tj ET");
        let content_stream = Stream::new(dictionary! {}, content.into_bytes());
        let content_id = doc.add_object(content_stream);

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(612),
                Object::Integer(792),
            ],
            "Contents" => content_id,
            "Resources" => resources_id,
        });

        page_ids.push(page_id);
    }

    let kids: Vec<Object> = page_ids.iter().map(|id| (*id).into()).collect();
    let pages_id = doc.add_object(dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => Object::Integer(texts.len() as i64),
    });

    // Set parent for all pages
    for page_id in &page_ids {
        if let Ok(page) = doc.get_object_mut(*page_id) {
            if let Ok(dict) = page.as_dict_mut() {
                dict.set("Parent", pages_id);
            }
        }
    }

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });

    doc.trailer.set("Root", catalog_id);

    let mut buf = Vec::new();
    doc.save_to(&mut buf).expect("Failed to generate test PDF");
    buf
}

// =============================================================================
// Pipeline Tests
// =============================================================================

#[test]
fn test_parse_single_page_pdf() {
    let pdf_bytes = create_test_pdf("Hello from LiteParse");
    let parser = LiteParse::new(ProcessingConfig::default());

    let result = parser.parse_bytes(pdf_bytes);
    assert!(result.is_ok(), "Failed to parse PDF: {:?}", result.err());

    let doc = result.unwrap();
    assert_eq!(doc.pages.len(), 1);
    assert_eq!(doc.metadata.page_count, 1);

    let page = &doc.pages[0];
    assert_eq!(page.page_number, 1);
    assert!((page.width - 612.0).abs() < 1.0);
    assert!((page.height - 792.0).abs() < 1.0);
}

#[test]
fn test_parse_extracts_text() {
    let pdf_bytes = create_test_pdf("Rust PDF Parsing");
    let parser = LiteParse::new(ProcessingConfig::default());

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    let page = &doc.pages[0];

    // The text should be present either in text_items or page.text
    let has_text = !page.text.is_empty() || !page.text_items.is_empty();
    assert!(has_text, "No text extracted from PDF");
}

#[test]
fn test_parse_multi_page_pdf() {
    let pdf_bytes = create_multi_page_pdf(&["Page One", "Page Two", "Page Three"]);
    let parser = LiteParse::new(ProcessingConfig::default());

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    assert_eq!(doc.pages.len(), 3);
    assert_eq!(doc.metadata.page_count, 3);

    assert_eq!(doc.pages[0].page_number, 1);
    assert_eq!(doc.pages[1].page_number, 2);
    assert_eq!(doc.pages[2].page_number, 3);
}

#[test]
fn test_parse_max_pages() {
    let pdf_bytes = create_multi_page_pdf(&["P1", "P2", "P3", "P4", "P5"]);
    let config = ProcessingConfig {
        max_pages: 2,
        ..ProcessingConfig::default()
    };
    let parser = LiteParse::new(config);

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    assert_eq!(doc.pages.len(), 2);
}

#[test]
fn test_parse_target_pages() {
    let pdf_bytes = create_multi_page_pdf(&["P1", "P2", "P3", "P4", "P5"]);
    let config = ProcessingConfig {
        target_pages: Some("1,3,5".to_string()),
        ..ProcessingConfig::default()
    };
    let parser = LiteParse::new(config);

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    assert_eq!(doc.pages.len(), 3);
    assert_eq!(doc.pages[0].page_number, 1);
    assert_eq!(doc.pages[1].page_number, 3);
    assert_eq!(doc.pages[2].page_number, 5);
}

#[test]
fn test_parse_invalid_bytes() {
    let parser = LiteParse::new(ProcessingConfig::default());
    let result = parser.parse_bytes(b"not a pdf".to_vec());
    assert!(result.is_err());
}

#[test]
fn test_parse_nonexistent_file() {
    let parser = LiteParse::new(ProcessingConfig::default());
    let result = parser.parse("/nonexistent/file.pdf");
    assert!(result.is_err());
}

// =============================================================================
// Output Format Tests
// =============================================================================

#[test]
fn test_json_output() {
    let pdf_bytes = create_test_pdf("JSON test");
    let parser = LiteParse::new(ProcessingConfig::default());

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    let json = format_json(&doc).unwrap();

    assert!(json.contains("\"page_count\": 1"));
    assert!(json.contains("\"pages\""));
}

#[test]
fn test_text_output() {
    let pdf_bytes = create_test_pdf("Text output test");
    let parser = LiteParse::new(ProcessingConfig::default());

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    let text = format_text(&doc);

    // Single page should not have headers
    assert!(!text.contains("--- Page"));
}

#[test]
fn test_text_output_multi_page() {
    let pdf_bytes = create_multi_page_pdf(&["Alpha", "Beta"]);
    let parser = LiteParse::new(ProcessingConfig::default());

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    let text = format_text(&doc);

    assert!(text.contains("--- Page 1 ---"));
    assert!(text.contains("--- Page 2 ---"));
}

// =============================================================================
// Engine Tests
// =============================================================================

#[test]
fn test_engine_name() {
    let parser = LiteParse::new(ProcessingConfig::default());
    assert_eq!(parser.engine_name(), "lopdf");
}

// =============================================================================
// Stats Tests
// =============================================================================

#[test]
fn test_processing_stats() {
    let pdf_bytes = create_test_pdf("Stats test");
    let parser = LiteParse::new(ProcessingConfig::default());

    let doc = parser.parse_bytes(pdf_bytes).unwrap();
    assert!(doc.stats.total_time_ms >= 0.0);
    assert!(doc.stats.parse_time_ms >= 0.0);
    assert!(doc.stats.parse_time_ms <= doc.stats.total_time_ms);
}
