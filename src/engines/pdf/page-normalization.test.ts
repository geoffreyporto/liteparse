import { describe, expect, it } from "vitest";
import {
  NORMALIZED_PAGE_CONTRACT_VERSION,
  normalizePdfPageContract,
  type PdfTextItemLike,
  type PdfViewportLike,
} from "./page-normalization.js";

function baseViewport(): PdfViewportLike {
  return {
    width: 612,
    height: 792,
    transform: [1, 0, 0, 1, 0, 0],
  };
}

function makeItem(overrides: Partial<PdfTextItemLike> = {}): PdfTextItemLike {
  return {
    str: "Hello",
    transform: [12, 0, 0, 12, 50, 700],
    width: 100,
    height: 12,
    fontName: "Helvetica",
    ...overrides,
  };
}

describe("normalized page contract boundary", () => {
  it("produces v1 normalized shape with stable text item fields", () => {
    const result = normalizePdfPageContract(baseViewport(), [makeItem()]);
    expect(result.contractVersion).toBe(NORMALIZED_PAGE_CONTRACT_VERSION);
    expect(result.width).toBe(612);
    expect(result.height).toBe(792);
    expect(result.garbledTextRegions).toBeUndefined();
    expect(result.textItems).toStrictEqual([
      {
        str: "Hello",
        x: 50,
        y: 700,
        width: 100,
        height: 12,
        w: 100,
        h: 12,
        r: 0,
        fontName: "Helvetica",
        fontSize: 12,
      },
    ]);
  });

  it("filters zero-size and off-page items", () => {
    const result = normalizePdfPageContract(baseViewport(), [
      makeItem({ width: 0 }), // zero-size
      makeItem({ transform: [12, 0, 0, 12, -10, 700] }), // off-page
      makeItem({ str: "Kept", transform: [10, 0, 0, 10, 100, 100], width: 60, height: 10 }),
    ]);
    expect(result.textItems.length).toBe(1);
    expect(result.textItems[0].str).toBe("Kept");
    expect(result.garbledTextRegions).toBeUndefined();
  });

  it("drops garbled text and records OCR-targeted garbled regions", () => {
    const garbled = `abc${String.fromCharCode(0xe123)}${String.fromCharCode(0xe234)}`;
    const result = normalizePdfPageContract(baseViewport(), [makeItem({ str: garbled })]);
    expect(result.textItems).toHaveLength(0);
    expect(result.garbledTextRegions).toHaveLength(1);
    expect(result.garbledTextRegions?.[0]).toStrictEqual({
      x: 50,
      y: 700,
      width: 100,
      height: 12,
    });
  });
});
