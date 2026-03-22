# Selective OCR Architecture — Phase 3

## Overview

**Problem**: PDFs often contain text embedded in images (logos, signature blocks, notices with formatted text). Current PDFium/lopdf extraction only gets native PDF text, missing image-embedded text.

**Solution**: Selective OCR — detect text-sparse regions in pages, render those regions to images, apply OCR, and merge results with native text.

## Phase 3: Region Detection & Merging (Complete)

### 1. Region Detection: `ocr_region_detection.rs`

Identifies areas where OCR should be applied.

**Strategy**:
- Divide page into grid cells (~50×50pt each)
- Calculate text coverage ratio per cell
- Mark cells with coverage <15% as needing OCR
- Merge adjacent cells to reduce fragmentation

**Key functions**:
- `detect_ocr_regions(page, density_threshold)` → `Vec<OcrRegion>`
- `merge_adjacent_regions(regions, cell_size)` → merged regions

**Tests (3)**:
- ✅ Empty page returns full-page region
- ✅ Fully-covered page returns no regions
- ✅ Sparse text returns detected regions

### 2. Result Merging: `ocr_processor.rs`

Combines OCR results with native text without duplication.

**Strategy**:
- For each OCR-extracted text item, check spatial overlap with native items
- If overlap >50%, discard OCR (native text is more reliable)
- Otherwise, add OCR item to output
- Re-sort by spatial position (top-left reading order)

**Key functions**:
- `merge_ocr_with_native(native, ocr) → Vec<TextItem>`
- `is_significant_overlap(a, b, threshold) → bool`

**Tests (4)**:
- ✅ No OCR items → returns native items unchanged
- ✅ Overlapping OCR items → removed (native preferred)
- ✅ Non-overlapping OCR items → added to output
- ✅ Overlap ratio calculation is correct

### 3. Configuration: `OcrProcessorConfig`

```rust
pub struct OcrProcessorConfig {
    pub enabled: bool,                    // Enable selective OCR
    pub render_dpi: u32,                  // DPI for page rendering (150 typical)
    pub text_density_threshold: f64,      // Threshold for sparse cells (0.15 = 15%)
    pub ocr_language: String,             // Language code ("eng", "spa", etc.)
}
```

## Phase 4: Implementation (Deferred)

### What's Needed

1. **Page Rendering** (`pdfium.rs`)
   ```rust
   fn render_page_to_image(page: &PdfPage, dpi: u16) -> CoreResult<Vec<u8>>
   ```
   - Use PDFium's `render_into_bitmap` API
   - Encode to PNG buffer
   - Called once per page

2. **Region Image Extraction**
   ```rust
   fn extract_region_image(page_image: &[u8], region: &OcrRegion) -> Vec<u8>
   ```
   - Crop PNG to region bounds
   - Scale coordinates from page→image space

3. **OCR Engine Integration**
   - Implement `OcrEngine` trait (currently defined in `src/engines/ocr/interface.rs`)
   - Tesseract.js variant for browser/Node.js
   - HTTP server variant for local services (EasyOCR, PaddleOCR)

4. **Main Orchestration** (`ocr_processor.rs`)
   ```rust
   pub fn process_page_ocr(page, ocr_engine, config) -> CoreResult<Vec<TextItem>>
   ```
   - Detect regions
   - Render page to image
   - For each region: extract image, call OCR, convert coordinates
   - Call `merge_ocr_with_native()` to combine

## Data Flow Diagram

```
PDF Page
  ↓
Extract Native Text (PDFium/lopdf) → TextItem[]
  ↓
detect_ocr_regions(page) → OcrRegion[]
  ↓
[Phase 4] render_page_to_image(page) → PNG bytes
  ↓
[Phase 4] For each OcrRegion:
  - Extract region from PNG
  - ocr_engine.recognize(region_image) → OcrResult[]
  - Convert OcrResult to TextItem[] (from_ocr=true)
  ↓
merge_ocr_with_native(native, ocr_extracted)
  ↓
Final TextItem[] (mixed: native + OCR, deduplicated)
```

## Example: Bank Statement with Embedded Notice

**Page content**:
- Native text: Statement headers, tables, numbers
- Embedded image: Notice box with formatted text and logo

**Process**:
1. Extract native: "BSSB Bank", table data, etc.
2. Detect regions: Notice image area detected as sparse (~5% text density)
3. [Phase 4] Render page → PNG
4. [Phase 4] Extract notice region → 200×100px image
5. [Phase 4] OCR notice → "Aviso Importante. Te invitamos a conocer el nuevo Estado de Cuenta..."
6. Merge: Append OCR notice text to native items
7. Output: Complete page with all text (native + image)

## Testing Strategy

**Phase 3** (complete):
- Unit tests for region detection (empty, full, sparse pages)
- Unit tests for merging (overlapping, non-overlapping, order)
- No real PDFs or OCR engines required

**Phase 4** (planned):
- Integration test with real PDF + embedded image
- Mock OCR engine returning known results
- Verify region extraction and coordinate conversion
- Verify merged output order and deduplication

## Usage in Future Releases

```rust
use liteparse_rust::{LiteParse, ProcessingConfig};
use liteparse_rust::processing::{detect_ocr_regions, merge_ocr_with_native, OcrProcessorConfig};

let config = ProcessingConfig::default();
let parser = LiteParse::new(config);
let doc = parser.parse("document.pdf")?;

// Enable OCR on sparse regions
let ocr_config = OcrProcessorConfig {
    enabled: true,
    render_dpi: 150,
    text_density_threshold: 0.15,
    ocr_language: "eng".to_string(),
};

// [Phase 4] Process each page with selective OCR
for page in &doc.pages {
    let regions = detect_ocr_regions(page, ocr_config.text_density_threshold);
    // Render, OCR, merge (in lib.rs pipeline)
}
```

## Files Modified/Created

| File | Phase | Status | LOC |
|------|-------|--------|-----|
| `src/processing/ocr_region_detection.rs` | 3 | ✅ Complete | ~200 |
| `src/processing/ocr_processor.rs` | 3 | ✅ Complete | ~150 |
| `src/processing/mod.rs` | 3 | ✅ Updated | +6 |
| `src/engines/pdf/pdfium.rs` | 4 | ⏳ Planned | TBD |
| `src/engines/ocr/*.rs` | 4 | ⏳ Planned | TBD |
| `src/lib.rs` | 4 | ⏳ Planned | +30 |

## References

- **Engine Abstraction**: [AGENTS.md](../AGENTS.md) — Key Design Decision #1
- **OCR Trait**: `src/engines/ocr/interface.rs` — Pre-defined, ready for implementation
- **Tesseract.js**: https://github.com/naptha/tesseract.js
- **EasyOCR**: https://github.com/JaidedAI/EasyOCR
