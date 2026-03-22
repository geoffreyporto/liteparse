//! Text cleanup implementation: margin detection and removal.
//!
//! This module implements the `TextCleaner` trait to remove margins and artifacts
//! from extracted text. Ported from `src/processing/cleanText.ts`.
//!
//! # Algorithm
//!
//! 1. **Detect margins per page**:
//!    - Left margin: Position of first non-whitespace character across all non-empty lines
//!    - Top margin: Index of first non-empty line
//!    - Bottom margin: Index of last non-empty line
//!    - Right margin: Trailing whitespace on each line
//!
//! 2. **Remove margins**:
//!    - Skip lines before top margin or after bottom margin
//!    - Strip trailing whitespace from each line
//!    - Remove leading characters up to left margin position
//!
//! 3. **Remove control characters**:
//!    - Replace null bytes (`\0`) with spaces
//!
//! # Complexity
//! - Time: O(n) where n = total characters across all pages
//! - Space: O(n) for rebuilt text strings
//!
//! # AGENTS.md Reference
//!
//! Maps to TypeScript `cleanText.ts` which is called by `grid.ts` in the
//! post-processing phase to prepare text for output.

use crate::core::types::{ParsedPage, ProcessingConfig};
use crate::processing::traits::{ProcessingResult, TextCleaner};

/// Default implementation of text cleanup operations.
#[derive(Debug, Default, Clone)]
pub struct TextCleanerImpl;

impl TextCleanerImpl {
    /// Creates a new text cleaner instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Detects margins from a single page's text.
    ///
    /// Returns (left_margin, top_margin, bottom_margin) or None if page is empty.
    fn detect_page_margins(text: &str) -> Option<(usize, usize, usize)> {
        let lines: Vec<&str> = text.split('\n').collect();

        let mut min_x: Option<usize> = None;
        let mut min_y: Option<usize> = None;
        let mut max_y: Option<usize> = None;

        // Find margins by scanning all non-empty lines
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Find first non-whitespace character position (left margin)
            // Using find() to locate the first non-whitespace character
            if let Some(x) = line.find(|c: char| !c.is_whitespace()) {
                if let Some(current_min) = min_x {
                    min_x = Some(current_min.min(x));
                } else {
                    min_x = Some(x);
                }
            }

            // Track first and last non-empty line (vertical margins)
            if min_y.is_none() {
                min_y = Some(index);
            }
            max_y = Some(index);
        }

        // Return margins only if all coordinates were detected
        match (min_x, min_y, max_y) {
            (Some(x), Some(y_min), Some(y_max)) => Some((x, y_min, y_max)),
            _ => None,
        }
    }
}

impl TextCleaner for TextCleanerImpl {
    fn clean_raw_text(
        &self,
        pages: &mut [ParsedPage],
        _config: &ProcessingConfig,
    ) -> ProcessingResult<()> {
        for page in pages {
            // Detect and remove margins on this page
            if let Some((left_margin, top_margin, bottom_margin)) =
                Self::detect_page_margins(&page.text)
            {
                let lines: Vec<&str> = page.text.split('\n').collect();
                let mut new_lines = Vec::with_capacity(lines.len());

                // Reconstruct text without margins
                for (index, line) in lines.iter().enumerate() {
                    // Skip lines before top margin or after bottom margin
                    if index < top_margin || index > bottom_margin {
                        continue;
                    }

                    // Remove trailing whitespace (right margin)
                    let trimmed_end = line.trim_end();

                    // Remove left margin (characters before first content column)
                    if trimmed_end.len() > left_margin {
                        new_lines.push(&trimmed_end[left_margin..]);
                    } else {
                        // Line is shorter than left margin position (shouldn't happen,
                        // but handle gracefully by keeping what's there)
                        new_lines.push(trimmed_end);
                    }
                }

                page.text = new_lines.join("\n");
            } else {
                // Page is entirely empty, clear it
                page.text.clear();
            }

            // Remove null characters and replace with spaces
            page.text = self.remove_control_chars(&page.text);
        }

        Ok(())
    }

    fn detect_left_margin(&self, text: &str) -> usize {
        let mut min_x: Option<usize> = None;

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Find first non-whitespace character position
            if let Some(x) = line.find(|c: char| !c.is_whitespace()) {
                min_x = Some(min_x.map_or(x, |current| current.min(x)));
            }
        }

        min_x.unwrap_or(0)
    }

    fn trim_vertical_margins(&self, text: &str) -> String {
        let lines: Vec<&str> = text.split('\n').collect();

        // Find first non-empty line
        let first_non_empty = lines.iter().position(|line| !line.trim().is_empty());

        // Find last non-empty line
        let last_non_empty = lines.iter().rposition(|line| !line.trim().is_empty());

        match (first_non_empty, last_non_empty) {
            (Some(first), Some(last)) if first <= last => {
                lines[first..=last].join("\n")
            }
            _ => String::new(), // All lines are empty
        }
    }

    fn remove_control_chars(&self, text: &str) -> String {
        // Replace null bytes with spaces
        // Also handles other control characters like \u0000
        text.replace('\0', " ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_left_margin_simple() {
        let cleaner = TextCleanerImpl::new();
        let text = "    hello\n    world";
        assert_eq!(cleaner.detect_left_margin(text), 4);
    }

    #[test]
    fn test_detect_left_margin_mixed_indentation() {
        let cleaner = TextCleanerImpl::new();
        let text = "    hello\n  world\n      foo";
        assert_eq!(cleaner.detect_left_margin(text), 2); // Minimum is 2
    }

    #[test]
    fn test_detect_left_margin_no_indentation() {
        let cleaner = TextCleanerImpl::new();
        let text = "hello\nworld";
        assert_eq!(cleaner.detect_left_margin(text), 0);
    }

    #[test]
    fn test_detect_left_margin_only_whitespace() {
        let cleaner = TextCleanerImpl::new();
        let text = "    \n  \n      ";
        assert_eq!(cleaner.detect_left_margin(text), 0);
    }

    #[test]
    fn test_trim_vertical_margins_simple() {
        let cleaner = TextCleanerImpl::new();
        let text = "\n\nhello\nworld\n\n";
        let result = cleaner.trim_vertical_margins(text);
        assert_eq!(result, "hello\nworld");
    }

    #[test]
    fn test_trim_vertical_margins_no_margins() {
        let cleaner = TextCleanerImpl::new();
        let text = "hello\nworld";
        let result = cleaner.trim_vertical_margins(text);
        assert_eq!(result, "hello\nworld");
    }

    #[test]
    fn test_trim_vertical_margins_empty() {
        let cleaner = TextCleanerImpl::new();
        let text = "\n\n\n";
        let result = cleaner.trim_vertical_margins(text);
        assert!(result.is_empty());
    }

    #[test]
    fn test_trim_vertical_margins_with_blank_lines_inside() {
        let cleaner = TextCleanerImpl::new();
        let text = "\n\nhello\n\nworld\n\n";
        let result = cleaner.trim_vertical_margins(text);
        // Should preserve blank lines inside content
        assert_eq!(result, "hello\n\nworld");
    }

    #[test]
    fn test_remove_control_chars_null_bytes() {
        let cleaner = TextCleanerImpl::new();
        let text = "hello\0world\0test";
        let result = cleaner.remove_control_chars(text);
        assert_eq!(result, "hello world test");
    }

    #[test]
    fn test_remove_control_chars_no_control_chars() {
        let cleaner = TextCleanerImpl::new();
        let text = "hello world";
        let result = cleaner.remove_control_chars(text);
        assert_eq!(result, "hello world");
    }

    #[test]
    fn test_clean_raw_text_simple() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![{
            let mut page = ParsedPage::new(1, 100.0, 100.0);
            page.text = "    hello world  \n    foo bar  ".to_string();
            page
        }];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        // Left margin (4 spaces), right margins (trailing spaces) removed
        assert_eq!(pages[0].text, "hello world\nfoo bar");
    }

    #[test]
    fn test_clean_raw_text_with_top_bottom_margins() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![{
            let mut page = ParsedPage::new(1, 100.0, 100.0);
            page.text = "\n\n    hello\n    world\n\n".to_string();
            page
        }];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        // Top/bottom empty lines and left margin removed
        assert_eq!(pages[0].text, "hello\nworld");
    }

    #[test]
    fn test_clean_raw_text_empty_page() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![{
            let mut page = ParsedPage::new(1, 100.0, 100.0);
            page.text = "\n\n\n".to_string();
            page
        }];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        assert!(pages[0].text.is_empty());
    }

    #[test]
    fn test_clean_raw_text_with_null_chars() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![{
            let mut page = ParsedPage::new(1, 100.0, 100.0);
            page.text = "    hello\0world  ".to_string();
            page
        }];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        assert_eq!(pages[0].text, "hello world");
    }

    #[test]
    fn test_clean_raw_text_multiple_pages() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![
            {
                let mut page = ParsedPage::new(1, 100.0, 100.0);
                page.text = "    page 1  ".to_string();
                page
            },
            {
                let mut page = ParsedPage::new(2, 100.0, 100.0);
                page.text = "  page 2  ".to_string();
                page
            },
        ];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        // Each page cleaned independently with its own margins
        assert_eq!(pages[0].text, "page 1");
        assert_eq!(pages[1].text, "page 2");
    }

    #[test]
    fn test_clean_raw_text_preserves_internal_whitespace() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![{
            let mut page = ParsedPage::new(1, 100.0, 100.0);
            page.text = "    hello    world  ".to_string();
            page
        }];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        // Internal spaces preserved, only margins removed
        assert_eq!(pages[0].text, "hello    world");
    }

    #[test]
    fn test_clean_raw_text_single_line_with_margins() {
        let cleaner = TextCleanerImpl::new();
        let config = ProcessingConfig::default();

        let mut pages = vec![{
            let mut page = ParsedPage::new(1, 100.0, 100.0);
            page.text = "    hello world  ".to_string();
            page
        }];

        cleaner
            .clean_raw_text(&mut pages, &config)
            .expect("clean_raw_text failed");

        assert_eq!(pages[0].text, "hello world");
    }

    #[test]
    fn test_detect_page_margins_with_content() {
        let text = "    hello\n    world\n    foo";
        let (left, top, bottom) = TextCleanerImpl::detect_page_margins(text)
            .expect("Expected margins to be detected");

        assert_eq!(left, 4);
        assert_eq!(top, 0);
        assert_eq!(bottom, 2);
    }

    #[test]
    fn test_detect_page_margins_with_empty_lines() {
        let text = "\n\n    hello\n    world\n\n";
        let (left, top, bottom) = TextCleanerImpl::detect_page_margins(text)
            .expect("Expected margins to be detected");

        assert_eq!(left, 4);
        assert_eq!(top, 2);
        assert_eq!(bottom, 3);
    }

    #[test]
    fn test_detect_page_margins_entirely_empty() {
        let text = "\n\n\n";
        assert!(TextCleanerImpl::detect_page_margins(text).is_none());
    }

    #[test]
    fn test_detect_page_margins_mixed_indentation() {
        let text = "  hello\n    world\n foo";
        let (left, top, bottom) = TextCleanerImpl::detect_page_margins(text)
            .expect("Expected margins to be detected");

        assert_eq!(left, 1); // Minimum of 2, 4, 1
        assert_eq!(top, 0);
        assert_eq!(bottom, 2);
    }
}
