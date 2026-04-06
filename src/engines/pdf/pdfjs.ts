import fs from "node:fs/promises";
import { PdfEngine, PdfDocument, PageData, Image, Annotation } from "./interface.js";
import { PdfiumRenderer } from "./pdfium-renderer.js";
import { importPdfJs } from "./pdfjsImporter.js";
import { normalizePdfPageContract } from "./page-normalization.js";

/** PDF.js internal document type - opaque to our code */
interface PdfJsDocument {
  numPages: number;
  getPage(pageNum: number): Promise<PdfJsPage>;
  getMetadata(): Promise<unknown>;
  destroy(): Promise<void>;
}

/** PDF.js internal page type */
interface PdfJsPage {
  getViewport(params: { scale: number }): PdfJsViewport;
  getTextContent(): Promise<PdfJsTextContent>;
  cleanup(): Promise<void>;
}

/** PDF.js viewport type */
interface PdfJsViewport {
  width: number;
  height: number;
  transform: number[];
}

/** PDF.js text content type */
interface PdfJsTextContent {
  items: PdfJsTextItem[];
}

/** PDF.js text item type */
interface PdfJsTextItem {
  str: string;
  transform: number[];
  width: number;
  height: number;
  fontName?: string;
}

/** Extended PdfDocument with internal PDF.js document reference */
interface PdfJsExtendedDocument extends PdfDocument {
  _pdfDocument: PdfJsDocument;
}

// Dynamic import of PDF.js
const { fn: getDocument, dir: PDFJS_DIR } = await importPdfJs();

const CMAP_URL = `${PDFJS_DIR}/cmaps/`;
const STANDARD_FONT_DATA_URL = `${PDFJS_DIR}/standard_fonts/`;
const CMAP_PACKED = true;

export class PdfJsEngine implements PdfEngine {
  name = "pdfjs";
  private pdfiumRenderer: PdfiumRenderer | null = null;
  private currentPdfPath: string | null = null;
  private currentPdfData: Uint8Array | null = null;

  async loadDocument(input: string | Uint8Array): Promise<PdfDocument> {
    let data: Uint8Array;
    if (typeof input === "string") {
      data = new Uint8Array(await fs.readFile(input));
      this.currentPdfPath = input;
    } else {
      // pdf.js requires a plain Uint8Array, not a Buffer subclass
      data = new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
      this.currentPdfPath = null;
    }

    // Store data for buffer-based rendering
    this.currentPdfData = data;

    const loadingTask = getDocument({
      data,
      cMapUrl: CMAP_URL,
      cMapPacked: CMAP_PACKED,
      standardFontDataUrl: STANDARD_FONT_DATA_URL,
    });

    const pdfDocument = await loadingTask.promise;
    const metadata = await pdfDocument.getMetadata();

    return {
      numPages: pdfDocument.numPages,
      data,
      metadata,
      _pdfDocument: pdfDocument,
    } as PdfJsExtendedDocument;
  }

  async extractPage(doc: PdfDocument, pageNum: number): Promise<PageData> {
    const pdfDocument = (doc as PdfJsExtendedDocument)._pdfDocument;
    const page = await pdfDocument.getPage(pageNum);

    const viewport = page.getViewport({ scale: 1.0 });
    const textContent = await page.getTextContent();
    const normalized = normalizePdfPageContract(viewport, textContent.items);

    const images: Image[] = [];

    // Skip annotation extraction - not currently used in processing pipeline
    // Can be re-enabled if needed for link extraction, etc.
    const annotations: Annotation[] = [];

    await page.cleanup();

    return {
      pageNum,
      width: normalized.width,
      height: normalized.height,
      textItems: normalized.textItems,
      images,
      annotations,
      garbledTextRegions: normalized.garbledTextRegions,
    };
  }

  async extractAllPages(
    doc: PdfDocument,
    maxPages?: number,
    targetPages?: string
  ): Promise<PageData[]> {
    const numPages = Math.min(doc.numPages, maxPages || doc.numPages);

    const pages: PageData[] = [];

    // Parse target pages if specified
    let pageNumbers: number[];
    if (targetPages) {
      pageNumbers = this.parseTargetPages(targetPages, doc.numPages);
    } else {
      pageNumbers = Array.from({ length: numPages }, (_, i) => i + 1);
    }

    for (const pageNum of pageNumbers) {
      if (maxPages && pages.length >= maxPages) {
        break;
      }
      const pageData = await this.extractPage(doc, pageNum);
      pages.push(pageData);
    }

    return pages;
  }

  async renderPageImage(_doc: PdfDocument, pageNum: number, dpi: number): Promise<Buffer> {
    if (!this.pdfiumRenderer) {
      this.pdfiumRenderer = new PdfiumRenderer();
    }

    // Use file path when available, otherwise pass buffer directly
    const pdfInput = this.currentPdfPath || this.currentPdfData;
    if (!pdfInput) {
      throw new Error("No PDF path or data available for rendering");
    }

    return await this.pdfiumRenderer.renderPageToBuffer(pdfInput, pageNum, dpi);
  }

  async close(doc: PdfDocument): Promise<void> {
    const pdfDocument = (doc as PdfJsExtendedDocument)._pdfDocument;
    if (pdfDocument && pdfDocument.destroy) {
      await pdfDocument.destroy();
    }

    // Clean up PDFium renderer (only if it was initialized)
    if (this.pdfiumRenderer) {
      await this.pdfiumRenderer.close();
      this.pdfiumRenderer = null;
    }
    this.currentPdfPath = null;
    this.currentPdfData = null;
  }

  private parseTargetPages(targetPages: string, maxPages: number): number[] {
    const pages: number[] = [];
    const parts = targetPages.split(",");

    for (const part of parts) {
      const trimmed = part.trim();
      if (trimmed.includes("-")) {
        // Range: "1-5"
        const [start, end] = trimmed.split("-").map((n) => parseInt(n.trim()));
        for (let i = start; i <= Math.min(end, maxPages); i++) {
          if (i >= 1) {
            pages.push(i);
          }
        }
      } else {
        // Single page: "10"
        const pageNum = parseInt(trimmed);
        if (pageNum >= 1 && pageNum <= maxPages) {
          pages.push(pageNum);
        }
      }
    }

    return [...new Set(pages)].sort((a, b) => a - b);
  }
}
