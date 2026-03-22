//! Output formatters (JSON, Text, Markdown).
//!
//! Converts parsed document data into the desired output format.
//! Follows the TypeScript output module pattern with `buildJSON`/`formatText`.

pub mod json_formatter;
pub mod text_formatter;

pub use json_formatter::{format_json, format_json_compact};
pub use text_formatter::{format_page_text, format_text};
