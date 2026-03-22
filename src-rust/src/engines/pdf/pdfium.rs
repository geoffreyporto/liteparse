//! PDF engine implementation using pdfium-render.
//!
//! This engine is preferred for spatial extraction because it provides real
//! character geometry instead of synthetic coordinates.

use super::interface::{PdfDocument as PdfDocumentTrait, PdfEngine, PdfInput};
use crate::core::errors::{CoreError, CoreResult};
use crate::core::types::{Bbox, DocumentMetadata, TextItem};
use crate::processing::traits::PageData;
use pdfium_render::prelude::*;
use std::collections::HashMap;

/// High-fidelity PDF engine backed by PDFium.
#[derive(Debug, Default, Clone)]
pub struct PdfiumEngine;

#[derive(Debug, Clone)]
struct GlyphSample {
    text: String,
    bbox: Bbox,
    font_name: String,
    font_size: f64,
    rotation: f64,
}

#[derive(Debug, Clone)]
struct GlyphRunBuilder {
    glyphs: Vec<GlyphSample>,
    text: String,
}

#[derive(Debug, Clone)]
struct SegmentGuide {
    bbox: Bbox,
    text: String,
}

impl PdfiumEngine {
    /// Creates a new PDFium engine.
    pub fn new() -> CoreResult<Self> {
        // Validate availability early without panicking.
        let _ = Self::bind_pdfium()?;
        Ok(Self)
    }

    /// Binds to the PDFium library (public for rendering in lib.rs).
    pub fn bind_pdfium_static() -> CoreResult<Pdfium> {
        Self::bind_pdfium()
    }

    fn bind_pdfium() -> CoreResult<Pdfium> {
        let env_path = std::env::var("LITEPARSE_PDFIUM_LIB_PATH").ok();
        let known_paths = [
            "/Volumes/Backup/Projects/src/heyzify/agentic-platform/agentic-core/.venv-onnx/lib/python3.13/site-packages/pypdfium2_raw/libpdfium.dylib",
            "/Volumes/Backup/Projects/src/heyzify/tools/pp-ocr-service/.venv/lib/python3.13/site-packages/pypdfium2_raw/libpdfium.dylib",
        ];

        let mut last_err: Option<pdfium_render::prelude::PdfiumError> = None;

        if let Some(path) = env_path
            && std::path::Path::new(&path).exists()
        {
            match Pdfium::bind_to_library(&path) {
                Ok(bindings) => return Ok(Pdfium::new(bindings)),
                Err(err) => last_err = Some(err),
            }
        }

        for path in known_paths {
            if std::path::Path::new(path).exists() {
                match Pdfium::bind_to_library(path) {
                    Ok(bindings) => return Ok(Pdfium::new(bindings)),
                    Err(err) => last_err = Some(err),
                }
            }
        }

        let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
            .or_else(|_| Pdfium::bind_to_system_library())
            .map_err(|e| CoreError::EngineNotAvailable {
                engine: "pdfium".to_string(),
                reason: last_err
                    .map_or_else(|| e.to_string(), |prior| format!("{prior}; fallback error: {e}")),
            })?;

        Ok(Pdfium::new(bindings))
    }

    fn parse_target_pages(spec: &str, max_page: usize) -> CoreResult<Vec<usize>> {
        let mut pages = Vec::new();

        for part in spec.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }

            if let Some((start_str, end_str)) = part.split_once('-') {
                let start: usize = start_str.trim().parse().map_err(|_| {
                    CoreError::PdfParsing(format!("Invalid page range start: '{start_str}'"))
                })?;
                let end: usize = end_str.trim().parse().map_err(|_| {
                    CoreError::PdfParsing(format!("Invalid page range end: '{end_str}'"))
                })?;

                if start == 0 || end == 0 {
                    return Err(CoreError::PdfParsing("Page numbers are 1-indexed".to_string()));
                }

                for page in start..=end.min(max_page) {
                    pages.push(page);
                }
            } else {
                let page: usize = part
                    .parse()
                    .map_err(|_| CoreError::PdfParsing(format!("Invalid page number: '{part}'")))?;

                if page == 0 {
                    return Err(CoreError::PdfParsing("Page numbers are 1-indexed".to_string()));
                }

                if page <= max_page {
                    pages.push(page);
                }
            }
        }

        pages.sort_unstable();
        pages.dedup();
        Ok(pages)
    }

    fn quantize_rotation(angle: f64) -> f64 {
        const CANDIDATES: [f64; 4] = [0.0, 90.0, 180.0, 270.0];
        let normalized = angle.rem_euclid(360.0);
        CANDIDATES
            .into_iter()
            .min_by(|a, b| {
                let da = (normalized - *a).abs();
                let db = (normalized - *b).abs();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(0.0)
    }

    fn should_split_run(prev: &GlyphSample, next: &GlyphSample, axis_gap: f64) -> bool {
        let avg_font = ((prev.font_size + next.font_size) / 2.0).max(1.0);
        let avg_height = ((prev.bbox.height + next.bbox.height) / 2.0).max(1.0);
        let avg_width = ((prev.bbox.width + next.bbox.width) / 2.0).max(0.8);

        // Dynamic join thresholds based on font metrics; this keeps headers together
        // while still splitting obvious word boundaries in body text.
        let max_gap_for_join = (avg_font * 0.30).clamp(0.85, 4.5).max(avg_width * 0.55);
        let max_cross_axis_delta = (avg_height * 0.55).clamp(1.25, 9.5);

        let prev_center_y = prev.bbox.y + (prev.bbox.height / 2.0);
        let next_center_y = next.bbox.y + (next.bbox.height / 2.0);
        let cross_axis_delta = (prev_center_y - next_center_y).abs();

        axis_gap > max_gap_for_join || cross_axis_delta > max_cross_axis_delta
    }

    fn is_space_friendly_boundary(prev_text: &str, next_text: &str) -> bool {
        let prev_char = prev_text.chars().last();
        let next_char = next_text.chars().next();

        match (prev_char, next_char) {
            (Some(prev), Some(next)) => {
                let prev_is_wordlike = prev.is_alphanumeric() || matches!(prev, '%' | ')' | ']' | '}' | ',' | '.');
                let next_is_wordlike = next.is_alphanumeric() || matches!(next, '(' | '[' | '{' | '$');

                if !prev_is_wordlike || !next_is_wordlike {
                    return false;
                }

                !matches!(next, ',' | '.' | ';' | ':' | ')' | ']' | '}')
            }
            _ => false,
        }
    }

    fn inferred_space_count(prev: &GlyphSample, next: &GlyphSample, axis_gap: f64) -> usize {
        if axis_gap <= 0.0 || !Self::is_space_friendly_boundary(&prev.text, &next.text) {
            return 0;
        }

        let avg_font = ((prev.font_size + next.font_size) / 2.0).max(1.0);
        let avg_width = ((prev.bbox.width + next.bbox.width) / 2.0).max(0.8);
        let nominal_space_width = (avg_font * 0.22).clamp(0.9, 3.0).max(avg_width * 0.45);
        let inference_threshold = (nominal_space_width * 0.55).clamp(0.5, 2.0);

        if axis_gap < inference_threshold {
            return 0;
        }

        let raw_count = (axis_gap / nominal_space_width).round() as usize;
        raw_count.clamp(1, 3)
    }

    fn should_repair_token_boundary(prev_text: &str, next_text: &str) -> bool {
        let prev_char = prev_text.chars().last();
        let next_char = next_text.chars().next();

        match (prev_char, next_char) {
            (Some(prev), Some(next)) => {
                let lower_to_upper = prev.is_lowercase() && next.is_uppercase();
                let alpha_to_digit = prev.is_alphabetic() && next.is_ascii_digit();
                let digit_to_alpha = prev.is_ascii_digit() && next.is_alphabetic();
                let punct_to_alpha = matches!(prev, '.' | '%' | ',') && next.is_alphabetic();

                lower_to_upper || alpha_to_digit || digit_to_alpha || punct_to_alpha
            }
            _ => false,
        }
    }

    fn inferred_token_boundary_space(prev: &GlyphSample, next: &GlyphSample, axis_gap: f64) -> usize {
        if axis_gap <= 0.0 || !Self::should_repair_token_boundary(&prev.text, &next.text) {
            return 0;
        }

        let avg_font = ((prev.font_size + next.font_size) / 2.0).max(1.0);
        let avg_width = ((prev.bbox.width + next.bbox.width) / 2.0).max(0.8);
        let repair_threshold = (avg_font * 0.11).clamp(0.45, 1.4).max(avg_width * 0.18);

        usize::from(axis_gap >= repair_threshold)
    }

    fn push_run(
        runs: &mut Vec<TextItem>,
        run: GlyphRunBuilder,
        page_num: usize,
        page_rotation: f64,
    ) {
        if run.glyphs.is_empty() {
            return;
        }

        let text = run.text.trim().to_string();
        if text.is_empty() {
            return;
        }

        let first = &run.glyphs[0];
        let mut merged = first.bbox.clone();
        let mut font_sum = 0.0;
        let mut font_count = 0usize;
        let mut font_name_counts: HashMap<&str, usize> = HashMap::new();

        for g in &run.glyphs {
            merged = merged.merge(&g.bbox);
            font_sum += g.font_size;
            font_count += 1;
            *font_name_counts.entry(g.font_name.as_str()).or_insert(0) += 1;
        }

        let font_name = font_name_counts
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .map(|(name, _)| name.to_string())
            .unwrap_or_else(|| "Unknown".to_string());

        let font_size = if font_count == 0 {
            first.font_size
        } else {
            font_sum / font_count as f64
        };

        runs.push(TextItem {
            text,
            bbox: merged,
            font_name,
            font_size,
            confidence: 1.0,
            rotation: Self::quantize_rotation(page_rotation),
            page_number: page_num,
            from_ocr: false,
            markup: None,
        });
    }

    fn collapse_spaces(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn compact_for_match(text: &str) -> String {
        text.chars()
            .filter(|ch| !ch.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect()
    }

    fn overlap_ratio(a: &Bbox, b: &Bbox) -> f64 {
        let x1 = a.x.max(b.x);
        let y1 = a.y.max(b.y);
        let x2 = a.x2().min(b.x2());
        let y2 = a.y2().min(b.y2());

        if x2 <= x1 || y2 <= y1 {
            return 0.0;
        }

        let intersection = (x2 - x1) * (y2 - y1);
        let min_area = a.area().min(b.area()).max(1.0);
        intersection / min_area
    }

    fn apply_segment_guides(runs: &mut [TextItem], segment_guides: &[SegmentGuide]) {
        for run in runs.iter_mut() {
            let run_compact = Self::compact_for_match(&run.text);
            if run_compact.len() < 6 {
                continue;
            }

            let compact_len = run_compact.chars().count();
            let is_long_span = compact_len > 120 || run.bbox.width > 550.0;
            if is_long_span {
                continue;
            }

            let mut best_guide: Option<&SegmentGuide> = None;
            let mut best_score = 0.0;

            for guide in segment_guides {
                let overlap = Self::overlap_ratio(&run.bbox, &guide.bbox);
                if overlap < 0.45 {
                    continue;
                }

                let guide_text = Self::collapse_spaces(&guide.text);
                if guide_text.is_empty() || !guide_text.contains(' ') {
                    continue;
                }

                // No length filter on guides — if the guide has spaces and high
                // overlap it is reliable regardless of length.

                let guide_compact = Self::compact_for_match(&guide_text);
                if guide_compact.is_empty() {
                    continue;
                }

                let shorter = guide_compact.len().min(run_compact.len()) as f64;
                let longer = guide_compact.len().max(run_compact.len()) as f64;
                let length_ratio = if longer > 0.0 { shorter / longer } else { 0.0 };

                let similar = guide_compact == run_compact
                    || ((guide_compact.contains(&run_compact)
                        || run_compact.contains(&guide_compact))
                        && length_ratio >= 0.72
                        && overlap >= 0.72);

                if !similar {
                    continue;
                }

                let score = overlap + (guide_text.matches(' ').count() as f64 * 0.02);
                if score > best_score {
                    best_score = score;
                    best_guide = Some(guide);
                }
            }

            if let Some(guide) = best_guide {
                run.text = Self::collapse_spaces(&guide.text);
            }
        }
    }

    fn normalize_glyphs_to_runs(
        mut glyphs: Vec<GlyphSample>,
        segment_guides: &[SegmentGuide],
        page_num: usize,
        page_rotation: f64,
    ) -> Vec<TextItem> {
        if glyphs.is_empty() {
            return Vec::new();
        }

        glyphs.sort_by(|a, b| {
            let y_cmp = a
                .bbox
                .y
                .partial_cmp(&b.bbox.y)
                .unwrap_or(std::cmp::Ordering::Equal);
            if y_cmp != std::cmp::Ordering::Equal {
                return y_cmp;
            }
            let x_cmp = a
                .bbox
                .x
                .partial_cmp(&b.bbox.x)
                .unwrap_or(std::cmp::Ordering::Equal);
            if x_cmp != std::cmp::Ordering::Equal {
                return x_cmp;
            }
            a.rotation
                .partial_cmp(&b.rotation)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // First pass: create logical lines with dynamic Y thresholds per font size.
        let mut lines: Vec<Vec<GlyphSample>> = Vec::new();
        let mut line_centers: Vec<f64> = Vec::new();
        let mut line_counts: Vec<usize> = Vec::new();
        let mut line_fonts: Vec<f64> = Vec::new();

        for glyph in glyphs {
            let glyph_center_y = glyph.bbox.y + (glyph.bbox.height / 2.0);
            let mut attached = false;

            for idx in 0..lines.len() {
                let avg_font = (line_fonts[idx] / line_counts[idx] as f64).max(1.0);
                let y_threshold = (avg_font * 0.5).clamp(1.2, 8.0);

                if (glyph_center_y - line_centers[idx]).abs() <= y_threshold {
                    lines[idx].push(glyph.clone());
                    line_centers[idx] =
                        ((line_centers[idx] * line_counts[idx] as f64) + glyph_center_y)
                            / (line_counts[idx] as f64 + 1.0);
                    line_fonts[idx] += glyph.font_size.max(1.0);
                    line_counts[idx] += 1;
                    attached = true;
                    break;
                }
            }

            if !attached {
                lines.push(vec![glyph.clone()]);
                line_centers.push(glyph_center_y);
                line_counts.push(1);
                line_fonts.push(glyph.font_size.max(1.0));
            }
        }

        // Second pass: split each line into word-like runs by X-gap + font-aware thresholds.
        let mut runs = Vec::new();
        for mut line in lines {
            line.sort_by(|a, b| {
                a.bbox
                    .x
                    .partial_cmp(&b.bbox.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            let mut current = GlyphRunBuilder {
                glyphs: Vec::new(),
                text: String::new(),
            };

            for glyph in line {
                let trimmed = glyph.text.trim();
                if trimmed.is_empty() {
                    if !current.glyphs.is_empty() {
                        let finished = GlyphRunBuilder {
                            glyphs: std::mem::take(&mut current.glyphs),
                            text: std::mem::take(&mut current.text),
                        };
                        Self::push_run(&mut runs, finished, page_num, page_rotation);
                    }
                    continue;
                }

                if let Some(prev) = current.glyphs.last() {
                    let axis_gap = (glyph.bbox.x - prev.bbox.x2()).max(0.0);
                    if Self::should_split_run(prev, &glyph, axis_gap) {
                        let finished = GlyphRunBuilder {
                            glyphs: std::mem::take(&mut current.glyphs),
                            text: std::mem::take(&mut current.text),
                        };
                        Self::push_run(&mut runs, finished, page_num, page_rotation);
                    }
                }

                if let Some(prev) = current.glyphs.last() {
                    let axis_gap = (glyph.bbox.x - prev.bbox.x2()).max(0.0);
                    let inferred_spaces = Self::inferred_space_count(prev, &glyph, axis_gap);
                    if inferred_spaces > 0 && !current.text.ends_with(' ') {
                        current.text.push_str(&" ".repeat(inferred_spaces));
                    } else {
                        let repaired_space =
                            Self::inferred_token_boundary_space(prev, &glyph, axis_gap);
                        if repaired_space > 0 && !current.text.ends_with(' ') {
                            current.text.push(' ');
                        }
                    }
                }

                current.text.push_str(trimmed);
                current.glyphs.push(glyph);
            }

            if !current.glyphs.is_empty() {
                Self::push_run(&mut runs, current, page_num, page_rotation);
            }
        }

        Self::apply_segment_guides(&mut runs, segment_guides);
        runs
    }

    /// Renders a PDF page to PNG bytes at the specified DPI.
    ///
    /// Uses PDFium's native rendering pipeline with `image` crate for PNG encoding.
    pub fn render_page_to_png(page: &PdfPage, dpi: u32) -> CoreResult<(Vec<u8>, u32, u32)> {
        let scale = dpi as f64 / 72.0;
        let width = (f64::from(page.width().value) * scale) as i32;
        let height = (f64::from(page.height().value) * scale) as i32;

        let bitmap = page
            .render(width, height, None)
            .map_err(|e| CoreError::PdfParsing(format!("Failed to render page: {e}")))?;

        let dyn_image = bitmap.as_image();

        let mut png_buf = std::io::Cursor::new(Vec::new());
        dyn_image
            .write_to(&mut png_buf, image::ImageFormat::Png)
            .map_err(|e| CoreError::PdfParsing(format!("Failed to encode PNG: {e}")))?;

        Ok((png_buf.into_inner(), width as u32, height as u32))
    }

    fn extract_text_items(page: &PdfPage, page_num: usize, page_rotation: f64) -> Vec<TextItem> {
        let Ok(text_page) = page.text() else {
            return Vec::new();
        };

        let mut glyphs = Vec::new();
        let mut segment_guides = Vec::new();
        let page_height = f64::from(page.height().value);

        for segment in text_page.segments().iter() {
            let bounds = segment.bounds();
            let x = f64::from(bounds.left().value);
            let width = f64::from(bounds.width().value);
            let height = f64::from(bounds.height().value);
            let y = page_height - f64::from(bounds.top().value);
            let text = Self::collapse_spaces(&segment.text());

            if text.is_empty() {
                continue;
            }

            let Ok(bbox) = Bbox::new(x, y, width.max(0.0), height.max(0.0)) else {
                continue;
            };

            segment_guides.push(SegmentGuide { bbox, text });
        }

        for ch in text_page.chars().iter() {
            let Some(content) = ch.unicode_string() else {
                continue;
            };

            if content.trim().is_empty() {
                continue;
            }

            let bounds = match ch.loose_bounds().or_else(|_| ch.tight_bounds()) {
                Ok(b) => b,
                Err(_) => continue,
            };

            // Convert from PDF bottom-left coords to top-left coords used by pipeline.
            let x = f64::from(bounds.left().value);
            let width = f64::from(bounds.width().value);
            let height = f64::from(bounds.height().value);
            let y = page_height - f64::from(bounds.top().value);

            let Ok(bbox) = Bbox::new(x, y, width.max(0.0), height.max(0.0)) else {
                continue;
            };

            glyphs.push(GlyphSample {
                text: content,
                bbox,
                font_name: ch.font_name(),
                font_size: f64::from(ch.scaled_font_size().value),
                rotation: ch
                    .angle_degrees()
                    .map(f64::from)
                    .map(Self::quantize_rotation)
                    .unwrap_or_else(|_| Self::quantize_rotation(page_rotation)),
            });
        }

        Self::normalize_glyphs_to_runs(glyphs, &segment_guides, page_num, page_rotation)
    }
}

impl PdfEngine for PdfiumEngine {
    fn name(&self) -> &str {
        "pdfium"
    }

    fn load_document(&self, input: &PdfInput) -> CoreResult<Box<dyn PdfDocumentTrait>> {
        let pdfium = Self::bind_pdfium()?;

        let doc = match input {
            PdfInput::FilePath(path) => pdfium
                .load_pdf_from_file(path, None)
                .map_err(|e| CoreError::PdfParsing(format!("Failed to load PDF via PDFium '{}': {e}", path.display())))?,
            PdfInput::Bytes(bytes) => pdfium
                .load_pdf_from_byte_vec(bytes.clone(), None)
                .map_err(|e| CoreError::PdfParsing(format!("Failed to parse PDF bytes via PDFium: {e}")))?,
        };

        let page_count = usize::from(doc.pages().len());

        let mut metadata = DocumentMetadata {
            page_count,
            ..DocumentMetadata::default()
        };

        if let Some(title) = doc.metadata().get(PdfDocumentMetadataTagType::Title) {
            metadata.title = Some(title.value().to_string());
        }

        if let Some(author) = doc.metadata().get(PdfDocumentMetadataTagType::Author) {
            metadata.author = Some(author.value().to_string());
        }

        let mut pages = Vec::with_capacity(page_count);
        for page_index in 0..page_count {
            let page_num = page_index + 1;
            let idx = u16::try_from(page_index).map_err(|_| {
                CoreError::PdfParsing(format!("Page index conversion failed for page {page_num}"))
            })?;

            let page = doc
                .pages()
                .get(idx)
                .map_err(|e| CoreError::PdfParsing(format!("Failed to get page {page_num}: {e}")))?;

            let rotation = page
                .rotation()
                .map(|r| f64::from(r.as_degrees()))
                .unwrap_or(0.0);

            pages.push(PageData {
                page_number: page_num,
                width: f64::from(page.width().value),
                height: f64::from(page.height().value),
                text_items: Self::extract_text_items(&page, page_num, rotation),
                images: vec![],
                rotation,
                rendered_image: None,
            });
        }

        Ok(Box::new(EagerPdfiumDocument { metadata, pages }))
    }
}

/// Lifetime-free PDF document representation extracted eagerly from PDFium.
struct EagerPdfiumDocument {
    metadata: DocumentMetadata,
    pages: Vec<PageData>,
}

impl PdfDocumentTrait for EagerPdfiumDocument {
    fn num_pages(&self) -> usize {
        self.pages.len()
    }

    fn metadata(&self) -> DocumentMetadata {
        self.metadata.clone()
    }

    fn extract_page(&self, page_num: usize) -> CoreResult<PageData> {
        if page_num == 0 || page_num > self.pages.len() {
            return Err(CoreError::PdfParsing(format!(
                "Page {page_num} not found (document has {} pages)",
                self.pages.len()
            )));
        }

        Ok(self.pages[page_num - 1].clone())
    }

    fn extract_all_pages(
        &self,
        max_pages: Option<usize>,
        target_pages: Option<&str>,
    ) -> CoreResult<Vec<PageData>> {
        let page_numbers = if let Some(spec) = target_pages {
            PdfiumEngine::parse_target_pages(spec, self.pages.len())?
        } else {
            let max = max_pages.unwrap_or(self.pages.len()).min(self.pages.len());
            (1..=max).collect()
        };

        let mut result = Vec::with_capacity(page_numbers.len());
        for page_num in page_numbers {
            result.push(self.extract_page(page_num)?);
        }

        Ok(result)
    }
}
