//! Tesseract CLI OCR engine.
//!
//! Calls the `tesseract` binary for OCR recognition. Requires `tesseract`
//! to be installed and accessible via PATH (e.g., `brew install tesseract`).
//!
//! Outputs TSV format (`--tsv`) which includes bounding boxes and confidence scores.

use super::interface::{OcrEngine, OcrOptions, OcrResult};
use crate::core::errors::{CoreError, CoreResult};
use std::io::Write;
use std::process::Command;

/// OCR engine backed by Tesseract CLI.
///
/// Invokes the system `tesseract` binary and parses TSV output for
/// bounding box and confidence data.
#[derive(Debug, Clone)]
pub struct TesseractEngine {
    binary_path: String,
}

impl TesseractEngine {
    /// Creates a new Tesseract engine, verifying the binary is available.
    pub fn new() -> CoreResult<Self> {
        let binary_path = Self::find_tesseract()?;
        Ok(Self { binary_path })
    }

    /// Creates a Tesseract engine with a specific binary path.
    pub fn with_path(path: &str) -> CoreResult<Self> {
        if !std::path::Path::new(path).exists() {
            return Err(CoreError::EngineNotAvailable {
                engine: "tesseract".to_string(),
                reason: format!("Binary not found at: {path}"),
            });
        }
        Ok(Self {
            binary_path: path.to_string(),
        })
    }

    fn find_tesseract() -> CoreResult<String> {
        // Check environment variable first
        if let Ok(path) = std::env::var("LITEPARSE_TESSERACT_PATH") {
            if std::path::Path::new(&path).exists() {
                return Ok(path);
            }
        }

        // Try common paths
        let candidates = [
            "/opt/homebrew/bin/tesseract",
            "/usr/local/bin/tesseract",
            "/usr/bin/tesseract",
        ];

        for path in candidates {
            if std::path::Path::new(path).exists() {
                return Ok(path.to_string());
            }
        }

        // Try `which tesseract`
        let output = Command::new("which")
            .arg("tesseract")
            .output()
            .map_err(|e| CoreError::EngineNotAvailable {
                engine: "tesseract".to_string(),
                reason: format!("Failed to search for tesseract: {e}"),
            })?;

        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return Ok(path);
            }
        }

        Err(CoreError::EngineNotAvailable {
            engine: "tesseract".to_string(),
            reason: "tesseract binary not found. Install via: brew install tesseract".to_string(),
        })
    }

    /// Parses Tesseract TSV output into OcrResult items.
    ///
    /// TSV columns: level, page_num, block_num, par_num, line_num, word_num,
    ///              left, top, width, height, conf, text
    fn parse_tsv(tsv_output: &str) -> Vec<OcrResult> {
        let mut results = Vec::new();

        for line in tsv_output.lines().skip(1) {
            // Skip header row
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 12 {
                continue;
            }

            // Only process word-level entries (level 5)
            let level: i32 = cols[0].parse().unwrap_or(0);
            if level != 5 {
                continue;
            }

            let text = cols[11].trim();
            if text.is_empty() {
                continue;
            }

            let confidence: f64 = cols[10].parse().unwrap_or(0.0);
            if confidence < 0.0 {
                continue; // -1 means empty/failed
            }

            let x: f64 = cols[6].parse().unwrap_or(0.0);
            let y: f64 = cols[7].parse().unwrap_or(0.0);
            let width: f64 = cols[8].parse().unwrap_or(0.0);
            let height: f64 = cols[9].parse().unwrap_or(0.0);

            results.push(OcrResult {
                text: text.to_string(),
                x,
                y,
                width,
                height,
                confidence: confidence / 100.0, // Tesseract uses 0-100
            });
        }

        results
    }
}

impl OcrEngine for TesseractEngine {
    fn name(&self) -> &str {
        "tesseract"
    }

    fn recognize(&self, image_data: &[u8], options: &OcrOptions) -> CoreResult<Vec<OcrResult>> {
        // Write image to temp file (Tesseract reads files, not stdin for all formats)
        let tmp_dir =
            tempfile::tempdir().map_err(|e| CoreError::FileIo(std::io::Error::other(e)))?;
        let input_path = tmp_dir.path().join("input.png");
        let output_path = tmp_dir.path().join("output");

        {
            let mut file = std::fs::File::create(&input_path)
                .map_err(|e| CoreError::FileIo(std::io::Error::other(e)))?;
            file.write_all(image_data)
                .map_err(|e| CoreError::FileIo(std::io::Error::other(e)))?;
        }

        // Run tesseract: input.png output -l <lang> --dpi <dpi> tsv
        // Note: "tsv" is an output config placed after the output basename.
        let output = Command::new(&self.binary_path)
            .arg(input_path.to_string_lossy().as_ref())
            .arg(output_path.to_string_lossy().as_ref())
            .arg("-l")
            .arg(&options.language)
            .arg("--dpi")
            .arg(options.dpi.to_string())
            .arg("tsv")
            .output()
            .map_err(|e| {
                CoreError::OcrProcessing(format!("Failed to run tesseract: {e}"))
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(CoreError::OcrProcessing(format!(
                "Tesseract failed (exit {}): {stderr}",
                output.status.code().unwrap_or(-1)
            )));
        }

        // Read TSV output file
        let tsv_path = tmp_dir.path().join("output.tsv");
        let tsv_content = std::fs::read_to_string(&tsv_path).map_err(|e| {
            CoreError::OcrProcessing(format!("Failed to read tesseract output: {e}"))
        })?;

        Ok(Self::parse_tsv(&tsv_content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tsv_basic() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t100\t50\t200\t30\t95.5\tHello\n\
                   5\t1\t1\t1\t1\t2\t320\t50\t180\t30\t88.2\tWorld";

        let results = TesseractEngine::parse_tsv(tsv);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].text, "Hello");
        assert!((results[0].confidence - 0.955).abs() < 0.001);
        assert_eq!(results[0].x, 100.0);
        assert_eq!(results[0].y, 50.0);
        assert_eq!(results[0].width, 200.0);
        assert_eq!(results[0].height, 30.0);
        assert_eq!(results[1].text, "World");
    }

    #[test]
    fn test_parse_tsv_skips_non_word_levels() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   1\t1\t1\t0\t0\t0\t0\t0\t612\t792\t-1\t\n\
                   2\t1\t1\t0\t0\t0\t50\t50\t500\t700\t-1\t\n\
                   5\t1\t1\t1\t1\t1\t100\t100\t80\t20\t92.0\tTest";

        let results = TesseractEngine::parse_tsv(tsv);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].text, "Test");
    }

    #[test]
    fn test_parse_tsv_skips_empty_text() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t100\t50\t200\t30\t95.0\t\n\
                   5\t1\t1\t1\t1\t2\t320\t50\t180\t30\t88.0\tWord";

        let results = TesseractEngine::parse_tsv(tsv);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].text, "Word");
    }

    #[test]
    fn test_parse_tsv_skips_negative_confidence() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t100\t50\t200\t30\t-1\tBad\n\
                   5\t1\t1\t1\t1\t2\t320\t50\t180\t30\t75.0\tGood";

        let results = TesseractEngine::parse_tsv(tsv);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].text, "Good");
    }

    #[test]
    fn test_parse_tsv_empty_input() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n";
        let results = TesseractEngine::parse_tsv(tsv);
        assert!(results.is_empty());
    }
}
