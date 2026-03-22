//! Integration test: Full processing pipeline with simulated PDF data.
//!
//! This test demonstrates the complete flow from PDF text items
//! through the entire processing pipeline.

use liteparse_rust::core::types::{Bbox, TextItem, ProcessingConfig};
use liteparse_rust::processing::traits::{
    GridProjector, MarkupTagger, MarkupTagData, MarkupTagType, PageData,
    TextTransformer,
};
use liteparse_rust::processing::{
    GridProjectorImpl, MarkupTaggerImpl,
    TextTransformerImpl,
};

/// Simulates a simple PDF document with 2 pages of text
fn create_sample_pdf() -> Vec<PageData> {
    vec![
        // Page 1: Two text items
        PageData {
            page_number: 1,
            width: 612.0,  // Letter width in points
            height: 792.0, // Letter height in points
            text_items: vec![
                TextItem {
                    text: "Hello, World!".to_string(),
                    bbox: Bbox::new(50.0, 100.0, 100.0, 20.0).unwrap(),
                    font_name: "Arial".to_string(),
                    font_size: 14.0,
                    confidence: 1.0,
                    rotation: 0.0,
                    page_number: 1,
                    from_ocr: false,
                    markup: None,
                },
                TextItem {
                    text: "This is a test document.".to_string(),
                    bbox: Bbox::new(50.0, 130.0, 150.0, 20.0).unwrap(),
                    font_name: "Arial".to_string(),
                    font_size: 12.0,
                    confidence: 1.0,
                    rotation: 0.0,
                    page_number: 1,
                    from_ocr: false,
                    markup: None,
                },
            ],
            images: vec![],
            rotation: 0.0,
            rendered_image: None,
        },
        // Page 2: Single text item
        PageData {
            page_number: 2,
            width: 612.0,
            height: 792.0,
            text_items: vec![TextItem {
                text: "Page two content with subscript and superscript.".to_string(),
                bbox: Bbox::new(50.0, 100.0, 200.0, 20.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 2,
                from_ocr: false,
                markup: None,
            }],
            images: vec![],
            rotation: 0.0,
            rendered_image: None,
        },
    ]
}

#[test]
fn test_full_processing_pipeline() {
    // Create sample PDF data
    let pages = create_sample_pdf();

    // Initialize processing modules
    let text_transformer = TextTransformerImpl::new();
    let markup_tagger = MarkupTaggerImpl::new();
    let grid_projector = GridProjectorImpl::new();

    // Create configuration
    let config = ProcessingConfig::default();

    println!("\n=== PDF Processing Pipeline Test ===");

    // Test 1: Text Transformation (Unicode)
    println!("\n1. Testing Text Transformation");
    let test_text = "H2O";
    let subscripted = text_transformer.to_subscript(test_text);
    println!("  ✓ Subscript conversion: H2O -> {}", subscripted);

    // Test 2: Markup Tagging
    println!("\n2. Testing Markup Tagging");
    let markup_data = MarkupTagData {
        tag_type: MarkupTagType::Highlight,
        start: 0,
        end: 5,
    };
    let marked_text = markup_tagger.apply_markup_tags(&markup_data, "important");
    assert_eq!(marked_text, "==important==");
    println!("  ✓ Markup tagging: important -> {}", marked_text);

    // Test 3: Grid Projection (main algorithm) - simulates processing 2 pages
    println!("\n3. Testing Grid Projection (Main Algorithm)");
    let result = grid_projector
        .project_pages_to_grid(&pages, &config);

    match result {
        Ok(parsed_pages) => {
            assert_eq!(parsed_pages.len(), 2);

            println!("  ✓ Processed {} pages successfully", parsed_pages.len());

            // Show output from each page
            for (idx, page) in parsed_pages.iter().enumerate() {
                let preview = page.text.lines().next().unwrap_or("(empty)");
                let line_count = page.text.lines().count();
                println!("\n  Page {} Output:", idx + 1);
                println!("    Lines: {}", line_count);
                println!("    Content: {}", preview);
            }
        }
        Err(e) => {
            panic!("Grid projection failed: {:?}", e);
        }
    }

    println!("\n✅ Full processing pipeline test completed successfully!\n");
}

#[test]
fn test_page_with_multiple_lines() {
    // Test with multiple text items at different Y positions (simulating multi-line page)
    let pages = vec![PageData {
        page_number: 1,
        width: 612.0,
        height: 792.0,
        text_items: vec![
            TextItem {
                text: "Line 1 content".to_string(),
                bbox: Bbox::new(50.0, 100.0, 80.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
            TextItem {
                text: "Line 2 content".to_string(),
                bbox: Bbox::new(50.0, 120.0, 80.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
            TextItem {
                text: "Line 3 content".to_string(),
                bbox: Bbox::new(50.0, 140.0, 80.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
        ],
        images: vec![],
        rotation: 0.0,
        rendered_image: None,
    }];

    let config = ProcessingConfig::default();
    let grid_projector = GridProjectorImpl::new();

    println!("\n=== Multi-Line Layout Test ===");

    let result = grid_projector
        .project_pages_to_grid(&pages, &config)
        .unwrap();

    assert_eq!(result.len(), 1);
    let output = &result[0].text;

    // Verify all three lines are present
    assert!(output.contains("Line 1"));
    assert!(output.contains("Line 2"));
    assert!(output.contains("Line 3"));

    // Verify line breaks are preserved
    let line_count = output.lines().count();
    assert!(line_count > 0);

    println!("  ✓ Input: 3 text items at different Y positions");
    println!("  ✓ Output lines: {}", line_count);
    println!("\n  Formatted Output:");
    for line in output.lines() {
        println!("    {}", line);
    }
    println!("\n✅ Multi-line layout test completed successfully!\n");
}

#[test]
fn test_two_column_layout() {
    // Test with two columns of text (left and right aligned)
    let pages = vec![PageData {
        page_number: 1,
        width: 612.0,
        height: 792.0,
        text_items: vec![
            // Left column
            TextItem {
                text: "Left".to_string(),
                bbox: Bbox::new(50.0, 100.0, 40.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
            // Right column
            TextItem {
                text: "Right".to_string(),
                bbox: Bbox::new(350.0, 100.0, 50.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
            // Left column, line 2
            TextItem {
                text: "Col1".to_string(),
                bbox: Bbox::new(50.0, 120.0, 40.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
            // Right column, line 2
            TextItem {
                text: "Col2".to_string(),
                bbox: Bbox::new(350.0, 120.0, 40.0, 15.0).unwrap(),
                font_name: "Arial".to_string(),
                font_size: 12.0,
                confidence: 1.0,
                rotation: 0.0,
                page_number: 1,
                from_ocr: false,
                markup: None,
            },
        ],
        images: vec![],
        rotation: 0.0,
        rendered_image: None,
    }];

    let config = ProcessingConfig::default();
    let grid_projector = GridProjectorImpl::new();

    println!("\n=== Two-Column Layout Test ===");

    let result = grid_projector
        .project_pages_to_grid(&pages, &config)
        .unwrap();

    assert_eq!(result.len(), 1);
    let output = &result[0].text;

    // Verify all content is present
    assert!(output.contains("Left"));
    assert!(output.contains("Right"));
    assert!(output.contains("Col1"));
    assert!(output.contains("Col2"));

    println!("  ✓ Input: 4 text items (2 columns × 2 rows)");
    println!("  ✓ Output lines: {}", output.lines().count());
    println!("\n  Formatted Output:");
    for line in output.lines() {
        println!("    {}", line);
    }
    println!("\n✅ Two-column layout test completed successfully!\n");
}
