# LiteParse - Agent Documentation (Rust Module Extension)

Este archivo extiende el AGENTS.md original para el desarrollo del módulo de processing en Rust.

---

## 🎯 PROJECT OVERVIEW (Rust Module)

### Contexto Principal
LiteParse es una librería open-source de parsing de PDF enfocada en extracción de texto espacial con bounding boxes precisos.

### Mi Objetivo Específico
Construir el módulo de **processing** totalmente en Rust basado en la versión TypeScript existente:
- **Fuente**: `src/processing/` (TypeScript)
- **Target**: `src-rust/processing/` (Rust)
- **Propósito**: Módulo de alto rendimiento para comunidad AI/Agentic AI
- **Requisito Crítico**: Mantener compatibilidad de output con versión TypeScript

### Estado del Desarrollador
- **Experiencia Rust**: Principiante-Intermedio (necesita guía en patrones avanzados)
- **Experiencia Open Source**: Primera contribución significativa
- **Stack Principal**: Python 3.12, Rust, FastAPI, AXUM
- **Hardware**: Mac Studio Pro Max 32GB RAM

---

## 🏗️ ARCHITECTURE (Clean Architecture + SOLID)

### Capas Arquitectónicas

### Archivos Clave del Proyecto Original
| Archivo | Propósito | Estado |
|---------|-----------|--------|
| `src/core/types.ts` | Tipos de dominio | ✅ Referencia para Rust |
| `src/core/config.ts` | Configuración | ✅ Referencia para Rust |
| `src/core/parser.ts` | Orquestador principal | ✅ Referencia para Rust |
| `src/processing/gridProjection.ts` | Layout espacial | 🔴 MÁS COMPLEJO (~1650 líneas) |
| `src/engines/` | PDF/OCR engines | ✅ Traits en Rust |

### Data Flow (Mantener Compatibilidad con AGENTS.md)

Input (File Path)
↓
[Conversion] → PDF (si es DOCX/XLSX/PPTX, usa LibreOffice/ImageMagick)
↓
[PDF Engine] → TextItems + Images + Metadata (PDF.js/PDFium)
↓
[OCR Engine] → OCR Results (solo en imágenes sin texto - Selective OCR)
↓
[Grid Projector] → Spatial Reconstruction (anchor-based layout)
│ ├── Build Bounding Boxes
│ ├── Handle Rotation (90°, 180°, 270°)
│ ├── Sort to Lines (Y-tolerance)
│ ├── Extract Anchors (left, right, center, floating)
│ ├── Detect Snapping
│ ├── Project to Grid
│ └── Apply Markup (sub/superscript)
↓
[Post-Processing] → Text Cleanup + Deduplication
↓
Output (JSON/Text con bounding boxes - compatible con TypeScript)


El módulo Rust debe seguir ESTE MISMO flujo para compatibilidad.
### Capas Arquitectónicas
┌────────────────────────────────────────-------------------──┐
│  PRESENTATION LAYER                                         │
│  - CLI (future)                                             │
│  - Library API (public Rust API)                            │
├──────────────────────────────────-------------------────────┤
│  APPLICATION LAYER                                          │
│  - Processing Pipeline                                      │
│  - Use Cases (project_page, extract_text, etc.)             │
├─────────────────────────────────-------------------─────────┤
│  DOMAIN LAYER                                               │
│  - Entities (TextItem, Bbox, ParsedPage)                    │
│  - Value Objects (Anchor, SnapType, Rotation)               │
│  - Business Logic (grid projection, anchor system)          │
├──────────────────────────────────────-------------------────┤
│  INFRASTRUCTURE LAYER                                       │
│  - PDF Engine Trait (PdfEngine)                             │
│  - OCR Engine Trait (OcrEngine)                             │
│  - File I/O                                                 │
└────────────────────────────────-------------------──────────┘

## 📁 DIRECTORY STRUCTURE (Rust Module)

```
liteparse/
├── AGENTS.md                         # ✅ Original (NO MODIFICAR)
├── AGENTS-RUST.md                    # ✅ Este archivo (EXTENSIÓN)
├── .clinerules                       # Claude Code
├── .cursorrules                      # Cursor IDE
│── .codexrules                       # Open Codex
├── src-rust/                         # 🆕 Módulo Rust (NUEVO)
│   ├── Cargo.toml
│   ├── .clippy.toml
│   ├── src/
│   │   ├── lib.rs                    # Public API
│   │   ├── core/                     # Dominio principal
│   │   │   ├── mod.rs
│   │   │   ├── config.rs             # Configuración
│   │   │   ├── types.rs              # Tipos de dominio
│   │   │   └── parser.rs             # Orquestador
│   │   ├── processing/               # 🎯 FOCO PRINCIPAL
│   │   │   ├── mod.rs
│   │   │   ├── grid_projection.rs    # ~1650 líneas TS → Rust
│   │   │   ├── bbox.rs               # Bounding boxes
│   │   │   ├── anchors.rs            # Sistema de anclajes
│   │   │   ├── rotation.rs           # Manejo de rotación
│   │   │   ├── ocr_integration.rs    # Integración OCR
│   │   │   └── cleanup.rs            # Limpieza de texto
│   │   ├── engines/                  # Abstracción de motores
│   │   │   ├── mod.rs
│   │   │   ├── pdf_engine.rs         # Trait PdfEngine
│   │   │   └── ocr_engine.rs         # Trait OcrEngine\
│   │   ├── output/
│   │   │   ├── mod.rs
│   │   │   ├── json_formatter.rs
│   │   │   └── text_formatter.rs
│   │   └── utils/                    # Utilidades puras
│   │       ├── mod.rs
│   │       ├── text_utils.rs
│   │       └── markup.rs
│   ├── tests/
│   │   ├── integration/
│   │   └── fixtures/
│   └── benches/                      # Benchmarks
├── src/                              # TypeScript original (REFERENCIA)
│   ├── core/
│   │   ├── types.ts                  # 🔴 Referencia para types.rs
│   │   ├── config.ts                 # 🔴 Referencia para config.rs
│   │   └── parser.ts                 # 🔴 Referencia para parser.rs
│   ├── processing/
│   │   ├── gridProjection.ts         # 🔴 Crítica (~1650 líneas)
│   │   ├── bbox.ts                   # 🟡 Referencia para bbox.rs
│   │   └── cleanText.ts              # 🟢 Referencia para cleanup.rs
│   ├── engines/
│   │   ├── pdf/                      # 🟡 Referencia para PdfEngine trait
│   │   └── ocr/                      # 🟡 Referencia para OcrEngine trait
│   └── output/                       # 🟢 Referencia para formatters
└── .github/
    └── workflows/
        └── rust-ci.yml               # CI/CD enterprise
```

### Principios SOLID Aplicados

| Principio | Aplicación en Rust | Ejemplo |
|-----------|-------------------|---------|
| **S** - Single Responsibility | Cada módulo tiene UNA responsabilidad | `bbox.rs` solo maneja bounding boxes |
| **O** - Open/Closed | Traits para extensibilidad | `trait PdfEngine { fn parse(...) }` |
| **I** - Interface Segregation | Traits mínimos y específicos | `OcrEngine` vs `PdfEngine` separados |
| **D** - Dependency Inversion | Depender de abstracciones | `fn process(engine: &dyn PdfEngine)` |

### Principios KISS y DRY

```rust
// ✅ KISS: Código claro sobre código "clever"
pub fn round_to_quarter(x: f64) -> f64 {
    (x * 4.0).round() / 4.0
}

// ❌ Evitar: Over-engineering innecesario
// No crear macros complejas si una función basta

// ✅ DRY: Utilidades compartidas
pub mod utils {
    pub mod text { ... }
    pub mod bbox { ... }
    pub mod anchors { ... }
}

### Engine Abstraction Pattern (AGENTS.md Key Design Decision #1)

```rust
// src-rust/src/engines/pdf_engine.rs
pub trait PdfEngine: Send + Sync {
    fn parse(&self, path: &str) -> Result<PdfDocument, PdfError>;
    fn get_metadata(&self) -> PdfMetadata;
}

// src-rust/src/engines/ocr_engine.rs
pub trait OcrEngine: Send + Sync {
    fn process_image(&self, image: &[u8]) -> Result<Vec<OcrBlock>, OcrError>;
}