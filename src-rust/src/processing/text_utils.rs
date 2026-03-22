//! Text transformation utilities: Unicode conversion and OCR artifact cleaning.
//!
//! This module implements the `TextTransformer` trait for converting text to subscript/superscript
//! and cleaning OCR artifacts commonly found in table recognition. Ported from `src/processing/textUtils.ts`.
//!
//! # Operations
//!
//! 1. **Subscript Conversion**: Convert ASCII characters to Unicode subscript equivalents
//!    - Numbers: 0-9 → ₀-₉
//!    - Letters: a, e, o, x, h, k, l, m, n, p, r, s, t
//!    - Operators: +, -
//!
//! 2. **Superscript Conversion**: Convert ASCII characters to Unicode superscript equivalents
//!    - Numbers: 0-9 → ⁰-⁹
//!    - Lowercase: a-z with full coverage
//!    - Uppercase: A, B, D, E, G, H, I, J, K, L, M, N, O, P, R, T, U, V, W
//!    - Operators: +, -
//!
//! 3. **OCR Artifact Cleaning**: Remove misread table borders and brackets
//!    - Pattern: `^[|[\](){}]+` or `[|[\](){}]+$` (leading/trailing)
//!    - Only cleans if remaining text is numeric-ish
//!
//! # Complexity
//! - Time: O(n) where n = text length
//! - Space: O(n) for converted strings
//!
//! # AGENTS.md Reference
//!
//! Maps to TypeScript `textUtils.ts` which is called by the processing pipeline
//! to normalize text output and clean OCR artifacts from financial documents.

use crate::processing::traits::TextTransformer;
use std::collections::HashMap;

/// Default implementation of text transformation operations.
#[derive(Debug, Default, Clone)]
pub struct TextTransformerImpl;

impl TextTransformerImpl {
    /// Creates a new text transformer instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Create the subscript character map.
    fn subscript_map() -> HashMap<char, char> {
        let mut map = HashMap::new();
        // Digits
        map.insert('0', '₀');
        map.insert('1', '₁');
        map.insert('2', '₂');
        map.insert('3', '₃');
        map.insert('4', '₄');
        map.insert('5', '₅');
        map.insert('6', '₆');
        map.insert('7', '₇');
        map.insert('8', '₈');
        map.insert('9', '₉');
        // Operators
        map.insert('+', '₊');
        map.insert('-', '₋');
        // Letters
        map.insert('a', 'ₐ');
        map.insert('e', 'ₑ');
        map.insert('o', 'ₒ');
        map.insert('x', 'ₓ');
        map.insert('ə', 'ₔ');
        map.insert('h', 'ₕ');
        map.insert('k', 'ₖ');
        map.insert('l', 'ₗ');
        map.insert('m', 'ₘ');
        map.insert('n', 'ₙ');
        map.insert('p', 'ₚ');
        map.insert('r', 'ᵣ');
        map.insert('s', 'ₛ');
        map.insert('t', 'ₜ');
        map
    }

    /// Create the superscript character map.
    fn superscript_map() -> HashMap<char, char> {
        let mut map = HashMap::new();
        // Digits
        map.insert('0', '⁰');
        map.insert('1', '¹');
        map.insert('2', '²');
        map.insert('3', '³');
        map.insert('4', '⁴');
        map.insert('5', '⁵');
        map.insert('6', '⁶');
        map.insert('7', '⁷');
        map.insert('8', '⁸');
        map.insert('9', '⁹');
        // Operators
        map.insert('+', '⁺');
        map.insert('-', '⁻');
        // Lowercase letters
        map.insert('a', 'ᵃ');
        map.insert('b', 'ᵇ');
        map.insert('c', 'ᶜ');
        map.insert('d', 'ᵈ');
        map.insert('e', 'ᵉ');
        map.insert('f', 'ᶠ');
        map.insert('g', 'ᵍ');
        map.insert('h', 'ʰ');
        map.insert('i', 'ⁱ');
        map.insert('j', 'ʲ');
        map.insert('k', 'ᵏ');
        map.insert('l', 'ˡ');
        map.insert('m', 'ᵐ');
        map.insert('n', 'ⁿ');
        map.insert('o', 'ᵒ');
        map.insert('p', 'ᵖ');
        map.insert('r', 'ʳ');
        map.insert('s', 'ˢ');
        map.insert('t', 'ᵗ');
        map.insert('u', 'ᵘ');
        map.insert('v', 'ᵛ');
        map.insert('w', 'ʷ');
        map.insert('x', 'ˣ');
        map.insert('y', 'ʸ');
        map.insert('z', 'ᶻ');
        // Uppercase letters
        map.insert('A', 'ᴬ');
        map.insert('B', 'ᴮ');
        map.insert('D', 'ᴰ');
        map.insert('E', 'ᴱ');
        map.insert('G', 'ᴳ');
        map.insert('H', 'ᴴ');
        map.insert('I', 'ᴵ');
        map.insert('J', 'ᴶ');
        map.insert('K', 'ᴷ');
        map.insert('L', 'ᴸ');
        map.insert('M', 'ᴹ');
        map.insert('N', 'ᴺ');
        map.insert('O', 'ᴼ');
        map.insert('P', 'ᴾ');
        map.insert('R', 'ᴿ');
        map.insert('T', 'ᵀ');
        map.insert('U', 'ᵁ');
        map.insert('V', 'ⱽ');
        map.insert('W', 'ᵂ');
        map
    }
}

impl TextTransformer for TextTransformerImpl {
    fn to_subscript(&self, input: &str) -> String {
        let sub_map = Self::subscript_map();

        // Check if all characters can be converted
        for ch in input.chars() {
            if !sub_map.contains_key(&ch) {
                // Return original if any character can't be converted
                return input.to_string();
            }
        }

        // Convert all characters
        input
            .chars()
            .map(|ch| sub_map.get(&ch).copied().unwrap_or(ch))
            .collect()
    }

    fn to_superscript(&self, input: &str) -> String {
        let post_map = Self::superscript_map();

        // Check if all characters can be converted
        for ch in input.chars() {
            if !post_map.contains_key(&ch) {
                // Return original if any character can't be converted
                return input.to_string();
            }
        }

        // Convert all characters
        input
            .chars()
            .map(|ch| post_map.get(&ch).copied().unwrap_or(ch))
            .collect()
    }

    fn clean_ocr_table_artifacts(&self, text: &str) -> String {
        let trimmed = text.trim();

        // Pattern for leading or trailing bracket-like characters
        // Matches: | [ ] ( ) { }
        // This regex finds leading and trailing artifacts
        let mut start_idx = 0;
        let mut end_idx = trimmed.len();

        // Remove leading artifacts
        for ch in trimmed.chars() {
            if matches!(ch, '|' | '[' | ']' | '(' | ')' | '{' | '}') {
                start_idx += ch.len_utf8();
            } else {
                break;
            }
        }

        // Remove trailing artifacts
        for ch in trimmed.chars().rev() {
            if matches!(ch, '|' | '[' | ']' | '(' | ')' | '{' | '}') {
                end_idx -= ch.len_utf8();
            } else {
                break;
            }
        }

        // Get the text without artifacts
        let cleaned = if start_idx < end_idx {
            trimmed[start_idx..end_idx].trim()
        } else {
            ""
        };

        // If we removed something and the result is not empty,
        // check if it looks numeric-ish
        if !cleaned.is_empty() && start_idx > 0 || end_idx < trimmed.len() {
            // Pattern for numeric-ish content:
            // - Numbers with commas, periods, spaces, asterisks, %, +, -
            // - Z or N/A
            // - Z or - alone
            let is_numeric = cleaned.chars().all(|ch| {
                ch.is_ascii_digit()
                    || matches!(ch, ',' | '.' | ' ' | '*' | '%' | '+' | '-' | 'Z' | 'N' | '/' | 'a' | 'A')
            });

            if is_numeric
                && (cleaned.chars().any(|ch| ch.is_ascii_digit())
                    || cleaned.contains('N')
                    || cleaned == "Z"
                    || cleaned == "Z-")
            {
                return cleaned.to_string();
            }
        }

        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_subscript_digits() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.to_subscript("0123456789"), "₀₁₂₃₄₅₆₇₈₉");
    }

    #[test]
    fn test_to_subscript_letters() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.to_subscript("h2o"), "ₕ₂ₒ");
    }

    #[test]
    fn test_to_subscript_operators() {
        let transformer = TextTransformerImpl::new();
        // 'a+' can be converted, but 'b' has no subscript
        // So entire string returns original
        assert_eq!(transformer.to_subscript("a+b"), "a+b");
        // But just 'a+' can be converted
        assert_eq!(transformer.to_subscript("a+"), "ₐ₊");
    }

    #[test]
    fn test_to_subscript_unsupported_chars() {
        let transformer = TextTransformerImpl::new();
        // Returns original if any character can't be converted
        assert_eq!(transformer.to_subscript("b123"), "b123");
        assert_eq!(transformer.to_subscript("abc"), "abc");
    }

    #[test]
    fn test_to_subscript_mixed() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.to_subscript("e=mc2"), "e=mc2"); // 'm' not in subscript map
    }

    #[test]
    fn test_to_superscript_digits() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.to_superscript("0123456789"), "⁰¹²³⁴⁵⁶⁷⁸⁹");
    }

    #[test]
    fn test_to_superscript_lowercase() {
        let transformer = TextTransformerImpl::new();
        // All lowercase letters are supported except 'q', 'z' is not in the map
        // So we test subset that are supported
        assert_eq!(
            transformer.to_superscript("abcdefghijklmnoprstuvwxy"),
            "ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸ"
        );
        // Full alphabet returns original because 'q' and 'z' don't have equivalents
        assert_eq!(
            transformer.to_superscript("abcdefghijklmnopqrstuvwxyz"),
            "abcdefghijklmnopqrstuvwxyz"
        );
    }

    #[test]
    fn test_to_superscript_uppercase() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.to_superscript("ABDEGHIJKLMNOPRTUVW"),
            "ᴬᴮᴰᴱᴳᴴᴵᴶᴷᴸᴹᴺᴼᴾᴿᵀᵁⱽᵂ"
        );
    }

    #[test]
    fn test_to_superscript_mixed() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.to_superscript("e=mc2"), "e=mc2"); // 'm' not in superscript
    }

    #[test]
    fn test_to_superscript_unsupported_chars() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.to_superscript("C"), "C"); // 'C' not in superscript map
    }

    #[test]
    fn test_clean_ocr_artifacts_simple_bracket() {
        let transformer = TextTransformerImpl::new();
        // Trailing bracket removed
        assert_eq!(
            transformer.clean_ocr_table_artifacts("44520]"),
            "44520"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_leading_pipe() {
        let transformer = TextTransformerImpl::new();
        // Leading pipe removed
        assert_eq!(transformer.clean_ocr_table_artifacts("|123"), "123");
    }

    #[test]
    fn test_clean_ocr_artifacts_trailing_pipe() {
        let transformer = TextTransformerImpl::new();
        // Trailing pipe removed
        assert_eq!(transformer.clean_ocr_table_artifacts("0.3|"), "0.3");
    }

    #[test]
    fn test_clean_ocr_artifacts_multiple_leading() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("[[123]]"),
            "123"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_with_whitespace() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("  |123|  "),
            "123"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_no_artifacts() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(transformer.clean_ocr_table_artifacts("123.45"), "123.45");
    }

    #[test]
    fn test_clean_ocr_artifacts_non_numeric_content() {
        let transformer = TextTransformerImpl::new();
        // Keep bracket if content is not numeric-ish
        assert_eq!(
            transformer.clean_ocr_table_artifacts("[note]"),
            "[note]"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_percentage() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("|45%"),
            "45%"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_with_comma() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("|44,520]"),
            "44,520"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_na_value() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("|N/A|"),
            "N/A"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_z_value() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("[Z]"),
            "Z"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_minus_sign() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("|-100|"),
            "-100"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_asterisk_prefix() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("|*100"),
            "*100"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_empty_after_cleanup() {
        let transformer = TextTransformerImpl::new();
        // If everything is artifacts, return trimmed original
        assert_eq!(
            transformer.clean_ocr_table_artifacts("|||"),
            "|||"
        );
    }

    #[test]
    fn test_clean_ocr_artifacts_only_whitespace_and_brackets() {
        let transformer = TextTransformerImpl::new();
        assert_eq!(
            transformer.clean_ocr_table_artifacts("[   ]"),
            "[   ]"
        );
    }
}
