# [RFC] Rust Processing Module - High-Performance PDF Text Extraction

## Proposal Summary

Build a **Rust processing module** for LiteParse to provide high-performance PDF text extraction with spatial layout reconstruction, maintaining full compatibility with the existing TypeScript output format.

As noted in [CONTRIBUTING.md](https://github.com/run-llama/liteparse/blob/main/CONTRIBUTING.md):

> While the project is in TypeScript today, I'm pretty open to porting to Rust if someone wanted to take that on as a contribution. The core algorithms and logic would be the same, just implemented in Rust instead of TypeScript.

## Motivation

### Why Rust?
- **Performance**: Significant speedup for CPU-intensive grid projection algorithms
- **Memory Safety**: No garbage collection pauses, predictable memory usage
- **Concurrency**: Native parallelism with Rayon for multi-page processing
- **Ecosystem**: Growing AI/ML community adoption

### Why This Module?
According to [`AGENTS.md`](https://github.com/run-llama/liteparse/blob/main/AGENTS.md), the `src/processing/gridProjection.ts` (~1650 lines) is the **most complex and important part** of the codebase. This is where Rust provides maximum value.

## Architecture

### Module Structure

```
src-rust/
├── Cargo.toml                    # Edition 2024, strict clippy lints
├── benches/
│   ├── grid_projection.rs        # Criterion benchmarks
│   └── bbox_operations.rs
├── src/
│   ├── lib.rs                    # Public API + LiteParse orchestrator
│   ├── core/
│   │   ├── mod.rs                # Re-exports
│   │   ├── types.rs              # Domain types (Bbox, TextItem, Anchor, etc.)
│   │   ├── config.rs             # Configuration with merge support
│   │   └── errors.rs             # Error types (thiserror 2.0)
│   ├── processing/
│   │   ├── mod.rs
│   │   └── traits.rs             # Processing pipeline trait definitions
│   ├── engines/
│   │   └── mod.rs                # PDF/OCR engine abstractions (future)
│   ├── output/
│   │   └── mod.rs                # Output formatters (future)
│   └── utils/
│       └── mod.rs                # Shared utilities (future)
└── tests/
    ├── integration/
    └── fixtures/
```

### Design Principles

| Principle | Application |
|-----------|-------------|
| **Clean Architecture** | Domain types in `core/`, contracts in `processing/traits.rs`, implementations separate |
| **SOLID** | 7 traits for DIP (`GridProjector`, `BboxBuilder`, `TextCleaner`, `OcrProcessor`, `TextTransformer`, `MarkupTagger`, `ProcessingPipeline`) |
| **KISS** | Idiomatic Rust: `Result<T, E>`, pattern matching, borrow checker |
| **DRY** | Shared `ToBbox` trait, `ProcessingConfig` builder pattern |

### TypeScript to Rust Mapping

| TypeScript File | Rust Trait | Purpose |
|-----------------|-----------|---------|
| `gridProjection.ts` (~1700 lines) | `GridProjector` | Spatial text layout reconstruction |
| `bbox.ts` | `BboxBuilder` | Bounding box construction + OCR filtering |
| `cleanText.ts` | `TextCleaner` | Margin detection and text cleanup |
| `ocrUtils.ts` | `OcrProcessor` | OCR result parsing + coordinate conversion |
| `textUtils.ts` | `TextTransformer` | Unicode sub/superscript + artifact cleaning |
| `markupUtils.ts` | `MarkupTagger` | Inline markup tag application |
| `grid.ts` | `ProcessingPipeline` | Pipeline orchestrator |

### Compatibility Guarantees

- Same output format as TypeScript version (JSON, Text)
- Same configuration options (defaults -> file config -> CLI options)
- Same engine abstraction pattern (trait-based)
- Same data flow (Input -> Conversion -> PDF -> OCR -> Grid -> Output)

## Current Progress (Phase 1 Complete)

### What's implemented

- **`core/types.rs`** (1247 lines) - All domain types with full test coverage:
  - `Bbox` with overlap detection, area calculation, merging
  - `TextItem` with OCR support, rotation validation, sub/superscript detection
  - `Anchor` with 1/4 unit precision rounding
  - `ProjectionTextBox`, `ParsedPage`, `ParsedDocument`
  - `ProcessingConfig` with builder pattern and validation
  - `ToBbox` trait for type conversions

- **`core/errors.rs`** - Complete error hierarchy (thiserror 2.0):
  - 9 error variants covering the full pipeline
  - `#[from]` conversions for `std::io::Error`, `serde_json::Error`, `TypeError`
  - `CoreResult<T>` type alias

- **`core/config.rs`** - Configuration merging:
  - `FileConfig` for JSON-based configuration
  - `ConfigBuilder` with merge order: defaults -> file -> CLI

- **`processing/traits.rs`** - 7 trait definitions mapping 1:1 to TypeScript modules

- **`Cargo.toml`** - Enterprise configuration:
  - Edition 2024, MSRV 1.85
  - Strict clippy lints (`deny` on `unwrap_used`, `expect_used`, `panic`, `todo`)
  - Criterion benchmarks, insta snapshot testing
  - Release profile with LTO

### Quality Metrics

| Metric | Status |
|--------|--------|
| `cargo check` | 0 errors, 0 warnings |
| `cargo test` | 52 tests passing (48 unit + 4 doc) |
| `cargo audit` | 0 vulnerabilities |
| `cargo clippy` | Clean |

## Implementation Plan

### Phase 1: Types & Configuration - COMPLETE
- [x] Domain types (`types.rs`) with validation and tests
- [x] Error hierarchy (`errors.rs`) with thiserror 2.0
- [x] Configuration merging (`config.rs`) with builder pattern
- [x] Processing traits (`traits.rs`) - 7 trait definitions
- [x] Cargo project with enterprise linting

### Phase 2: Core Processing (Next)
- [ ] `clean_text.rs` - Text cleanup (~50 TS lines)
- [ ] `text_utils.rs` - Unicode transformations (~80 TS lines)
- [ ] `markup_utils.rs` - Markup tags (~30 TS lines)
- [ ] `ocr_utils.rs` - OCR parsing (~60 TS lines)
- [ ] `bbox.rs` - Bounding box operations (~200 TS lines)
- [ ] `grid_projection.rs` - Main algorithm (~1700 TS lines)

### Phase 3: Engine Integration
- [ ] `PdfEngine` trait + implementations
- [ ] `OcrEngine` trait + implementations
- [ ] Selective OCR (only on images without text)

### Phase 4: Testing & Validation
- [ ] Integration tests with sample PDFs
- [ ] Snapshot tests for output compatibility with TypeScript version
- [ ] Criterion benchmarks vs TypeScript
- [ ] Documentation

## Security & Quality Standards

| Standard | Implementation |
|----------|----------------|
| **Rust Official** | `cargo clippy` with 0 warnings |
| **Google Fuchsia** | Target >=80% test coverage |
| **Apollo GraphQL** | `thiserror` for errors, `tracing` for logging |
| **Sonatype** | `cargo audit` in CI/CD, `unsafe_code = "deny"` |

## Collaboration Approach

### For Maintainers
- I will **not** modify existing TypeScript code
- All Rust code lives in `src-rust/` (completely separate)
- Output format remains **100% compatible**
- Happy to iterate based on feedback

### What I Need
- [ ] Confirmation this aligns with project roadmap
- [ ] Access to sample PDFs for testing (or guidance on fixtures)
- [ ] Code review on architecture before deep implementation
- [ ] Guidance on integration with existing CLI/library

### My Background
- Senior Developer (LLMs & NLP)
- Stack: Python 3.12, Rust, FastAPI, AXUM
- First significant open source contribution

## References

| Document | URL |
|----------|-----|
| AGENTS.md | https://github.com/run-llama/liteparse/blob/main/AGENTS.md |
| CONTRIBUTING.md | https://github.com/run-llama/liteparse/blob/main/CONTRIBUTING.md |
| Processing README | https://github.com/run-llama/liteparse/blob/main/src/processing/README.md |
| My Fork | https://github.com/geoffreyporto/liteparse |

---

*Thank you for considering this contribution! I'm excited to help make LiteParse faster and more accessible to the Rust/AI community.*
