//! Configuration management for LiteParse processing pipeline.
//!
//! # AGENTS.md Reference
//!
//! Key Design Decision #4: Configuration Merging
//! Uses a default-first approach where users only override what they need.
//! Configuration flows: defaults → file config → CLI options.

use crate::core::errors::{CoreError, CoreResult};
use crate::core::types::{OutputFormat, ProcessingConfig};
use serde::{Deserialize, Serialize};

/// File-based configuration (from liteparse.json or similar).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FileConfig {
    /// OCR settings
    pub ocr: Option<OcrConfig>,
    /// Processing settings
    pub processing: Option<ProcessingFileConfig>,
    /// Output settings
    pub output: Option<OutputFileConfig>,
}

/// OCR-specific file configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrConfig {
    /// Whether OCR is enabled.
    pub enabled: Option<bool>,
    /// Whether OCR runs only on embedded images.
    pub only_on_images: Option<bool>,
    /// Minimum confidence threshold (0.0-1.0).
    pub confidence_threshold: Option<f64>,
    /// Maximum images to OCR per page.
    pub max_images_per_page: Option<usize>,
}

/// Processing-specific file configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingFileConfig {
    /// Y-tolerance for line grouping (points).
    pub y_tolerance: Option<f64>,
    /// Anchor precision for grid snapping.
    pub anchor_precision: Option<f64>,
    /// Whether to detect multi-column layouts.
    pub detect_columns: Option<bool>,
    /// Whether to handle rotated text.
    pub handle_rotation: Option<bool>,
}

/// Output-specific file configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputFileConfig {
    /// Output format ("json", "text", "markdown").
    pub format: Option<String>,
    /// Whether to include metadata in output.
    pub include_metadata: Option<bool>,
}

/// Configuration builder with merge support.
pub struct ConfigBuilder {
    defaults: ProcessingConfig,
    file_config: Option<FileConfig>,
    cli_overrides: Option<ProcessingConfig>,
}

impl ConfigBuilder {
    /// Creates new config builder with defaults.
    pub fn new() -> Self {
        Self {
            defaults: ProcessingConfig::default(),
            file_config: None,
            cli_overrides: None,
        }
    }

    /// Loads file-based configuration.
    pub fn with_file_config(mut self, config: FileConfig) -> Self {
        self.file_config = Some(config);
        self
    }

    /// Applies CLI option overrides.
    pub fn with_cli_overrides(mut self, overrides: ProcessingConfig) -> Self {
        self.cli_overrides = Some(overrides);
        self
    }

    /// Builds final configuration with merge order:
    /// defaults → file config → CLI options
    pub fn build(self) -> CoreResult<ProcessingConfig> {
        let mut config = self.defaults;

        // Apply file config overrides
        if let Some(file) = self.file_config {
            if let Some(ocr) = file.ocr {
                config.ocr_enabled = ocr.enabled.unwrap_or(config.ocr_enabled);
                config.ocr_only_on_images = ocr.only_on_images.unwrap_or(config.ocr_only_on_images);
                config.ocr_confidence_threshold = ocr
                    .confidence_threshold
                    .unwrap_or(config.ocr_confidence_threshold);
                config.max_images_per_page = ocr
                    .max_images_per_page
                    .unwrap_or(config.max_images_per_page);
            }
            if let Some(processing) = file.processing {
                config.y_tolerance = processing.y_tolerance.unwrap_or(config.y_tolerance);
                config.anchor_precision = processing
                    .anchor_precision
                    .unwrap_or(config.anchor_precision);
                config.detect_columns = processing.detect_columns.unwrap_or(config.detect_columns);
                config.handle_rotation =
                    processing.handle_rotation.unwrap_or(config.handle_rotation);
            }
            if let Some(output) = file.output
                && let Some(format) = output.format
            {
                config.output_format = match format.as_str() {
                    "json" => OutputFormat::Json,
                    "text" => OutputFormat::Text,
                    "markdown" => OutputFormat::Markdown,
                    _ => {
                        return Err(CoreError::InvalidConfig {
                            field: "output.format".to_string(),
                            value: format,
                        });
                    }
                };
            }
        }

        // Apply CLI overrides (highest priority)
        if let Some(cli) = self.cli_overrides {
            config.ocr_enabled = cli.ocr_enabled;
            config.ocr_only_on_images = cli.ocr_only_on_images;
            config.ocr_confidence_threshold = cli.ocr_confidence_threshold;
            config.max_images_per_page = cli.max_images_per_page;
            config.y_tolerance = cli.y_tolerance;
            config.anchor_precision = cli.anchor_precision;
            config.detect_columns = cli.detect_columns;
            config.handle_rotation = cli.handle_rotation;
            config.output_format = cli.output_format;
        }

        // Validate final configuration
        config.validate()?;

        Ok(config)
    }
}

impl Default for ConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

// ============= TESTS =============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_builder_default() {
        let config = ConfigBuilder::new().build().unwrap();
        assert_eq!(config.y_tolerance, 3.0);
        assert!(config.ocr_enabled);
    }

    #[test]
    fn test_config_merge_order() {
        let file_config = FileConfig {
            ocr: Some(OcrConfig {
                enabled: Some(false),
                only_on_images: None,
                confidence_threshold: None,
                max_images_per_page: None,
            }),
            processing: None,
            output: None,
        };

        let cli_override = ProcessingConfig::builder()
            .ocr_enabled(true) // CLI overrides file config
            .build()
            .unwrap();

        let config = ConfigBuilder::new()
            .with_file_config(file_config)
            .with_cli_overrides(cli_override)
            .build()
            .unwrap();

        // CLI should win over file config
        assert!(config.ocr_enabled);
    }

    #[test]
    fn test_invalid_output_format() {
        let file_config = FileConfig {
            ocr: None,
            processing: None,
            output: Some(OutputFileConfig {
                format: Some("invalid".to_string()),
                include_metadata: None,
            }),
        };

        let result = ConfigBuilder::new().with_file_config(file_config).build();

        assert!(result.is_err());
        assert!(matches!(result, Err(CoreError::InvalidConfig { .. })));
    }
}
