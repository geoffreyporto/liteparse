//! Markup tag application utilities.
//!
//! This module implements the `MarkupTagger` trait for applying inline markup tags
//! (strikethrough, underline, highlight, etc.) to text. Ported from `src/processing/markupUtils.ts`.
//!
//! # Markup Types
//!
//! Supported inline markups:
//! - **Strikethrough**: `~~text~~`
//! - **Underline**: `__text__`
//! - **Squiggly** (wavy underline): `__text__` (currently same as underline)
//! - **Highlight**: `==text==`
//!
//! # Algorithm
//!
//! The apply_markup_tags function wraps text with appropriate delimiters based on the
//! tag type. Multiple tags can be applied by calling the function sequentially.
//!
//! # Complexity
//! - Time: O(n) where n = length of text
//! - Space: O(n) for the wrapped text string
//!
//! # AGENTS.md Reference
//!
//! Maps to TypeScript `markupUtils.ts` which applies PDF annotation-based markup
//! to text items during the processing pipeline.

use crate::processing::traits::{MarkupTagData, MarkupTagType, MarkupTagger};

/// Default implementation of markup tagging operations.
#[derive(Debug, Default, Clone)]
pub struct MarkupTaggerImpl;

impl MarkupTaggerImpl {
    /// Creates a new markup tagger instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl MarkupTagger for MarkupTaggerImpl {
    fn apply_markup_tags(&self, markup: &MarkupTagData, text: &str) -> String {
        match markup.tag_type {
            MarkupTagType::Strikeout => format!("~~{}~~", text),
            MarkupTagType::Underline => format!("__{text}__"),
            MarkupTagType::Squiggly => format!("__{text}__"), // Squiggly treated as underline for now
            MarkupTagType::Highlight => format!("=={text}=="),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_strikeout() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Strikeout,
            start: 0,
            end: 5,
        };

        let result = tagger.apply_markup_tags(&markup, "hello");
        assert_eq!(result, "~~hello~~");
    }

    #[test]
    fn test_apply_underline() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Underline,
            start: 0,
            end: 5,
        };

        let result = tagger.apply_markup_tags(&markup, "world");
        assert_eq!(result, "__world__");
    }

    #[test]
    fn test_apply_squiggly() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Squiggly,
            start: 0,
            end: 5,
        };

        let result = tagger.apply_markup_tags(&markup, "error");
        // Squiggly is treated as underline
        assert_eq!(result, "__error__");
    }

    #[test]
    fn test_apply_highlight() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Highlight,
            start: 0,
            end: 5,
        };

        let result = tagger.apply_markup_tags(&markup, "focus");
        assert_eq!(result, "==focus==");
    }

    #[test]
    fn test_apply_markup_empty_text() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Highlight,
            start: 0,
            end: 0,
        };

        let result = tagger.apply_markup_tags(&markup, "");
        assert_eq!(result, "====");
    }

    #[test]
    fn test_apply_markup_with_spaces() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Underline,
            start: 0,
            end: 11,
        };

        let result = tagger.apply_markup_tags(&markup, "hello world");
        assert_eq!(result, "__hello world__");
    }

    #[test]
    fn test_apply_markup_with_special_chars() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Strikeout,
            start: 0,
            end: 5,
        };

        let result = tagger.apply_markup_tags(&markup, "test!");
        assert_eq!(result, "~~test!~~");
    }

    #[test]
    fn test_apply_markup_long_text() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Highlight,
            start: 0,
            end: 50,
        };

        let long_text = "This is a longer piece of text for testing";
        let result = tagger.apply_markup_tags(&markup, long_text);
        assert_eq!(result, format!("=={long_text}=="));
    }

    #[test]
    fn test_apply_markup_unicode_text() {
        let tagger = MarkupTaggerImpl::new();
        let markup = MarkupTagData {
            tag_type: MarkupTagType::Underline,
            start: 0,
            end: 7,
        };

        let result = tagger.apply_markup_tags(&markup, "café☕");
        assert_eq!(result, "__café☕__");
    }

    #[test]
    fn test_apply_markup_all_types() {
        let tagger = MarkupTaggerImpl::new();
        let text = "test";

        // Test all tag types
        let strikeout = tagger.apply_markup_tags(
            &MarkupTagData {
                tag_type: MarkupTagType::Strikeout,
                start: 0,
                end: 4,
            },
            text,
        );
        assert_eq!(strikeout, "~~test~~");

        let underline = tagger.apply_markup_tags(
            &MarkupTagData {
                tag_type: MarkupTagType::Underline,
                start: 0,
                end: 4,
            },
            text,
        );
        assert_eq!(underline, "__test__");

        let squiggly = tagger.apply_markup_tags(
            &MarkupTagData {
                tag_type: MarkupTagType::Squiggly,
                start: 0,
                end: 4,
            },
            text,
        );
        assert_eq!(squiggly, "__test__");

        let highlight = tagger.apply_markup_tags(
            &MarkupTagData {
                tag_type: MarkupTagType::Highlight,
                start: 0,
                end: 4,
            },
            text,
        );
        assert_eq!(highlight, "==test==");
    }
}
