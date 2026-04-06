import { TextItem } from "../../core/types.js";
import { BoundingBox } from "./interface.js";

/** Version marker for the internal normalized-page boundary contract. */
export const NORMALIZED_PAGE_CONTRACT_VERSION = "v1";

/** PDF.js viewport subset required by normalization logic. */
export interface PdfViewportLike {
  width: number;
  height: number;
  transform: number[];
}

/** PDF.js text item subset required by normalization logic. */
export interface PdfTextItemLike {
  str: string;
  transform: number[];
  width: number;
  height: number;
  fontName?: string;
}

/** Normalized page payload consumed by the rest of the parse pipeline. */
export interface NormalizedPageContractV1 {
  contractVersion: typeof NORMALIZED_PAGE_CONTRACT_VERSION;
  width: number;
  height: number;
  textItems: TextItem[];
  garbledTextRegions?: BoundingBox[];
}

/**
 * Normalize PDF.js page text content into LiteParse's stable internal page contract.
 *
 * This helper is intentionally engine-agnostic: any engine (PDF.js/PDFium/Rust bridge)
 * can target this same shape to minimize churn in processing/output layers.
 */
export function normalizePdfPageContract(
  viewport: PdfViewportLike,
  rawItems: PdfTextItemLike[]
): NormalizedPageContractV1 {
  const viewportWidth = viewport.width;
  const viewportHeight = viewport.height;
  const viewportTransform = viewport.transform;

  const textItems: TextItem[] = [];
  const garbledTextRegions: BoundingBox[] = [];

  for (const item of rawItems) {
    // Skip items with zero dimensions
    if (item.height === 0 || item.width === 0) continue;

    // Apply viewport transformation to convert PDF coordinates to screen coordinates
    const cm = multiplyMatrices(viewportTransform, item.transform);

    // Get lower-left corner (text space origin)
    const ll = applyTransformation({ x: 0, y: 0 }, cm);

    // Preserve axis association (avoid SVD x/y swaps).
    const scaleX = Math.sqrt(item.transform[0] ** 2 + item.transform[1] ** 2);
    const scaleY = Math.sqrt(item.transform[2] ** 2 + item.transform[3] ** 2);

    // Transform upper-right corner.
    const ur = applyTransformation({ x: item.width / scaleX, y: item.height / scaleY }, cm);

    const left = Math.min(ll.x, ur.x);
    const right = Math.max(ll.x, ur.x);
    const top = Math.min(ll.y, ur.y);
    const bottom = Math.max(ll.y, ur.y);

    // Skip off-page text.
    if (top < 0 || left < 0 || top > viewportHeight || left > viewportWidth) continue;

    const width = right - left;
    const height = bottom - top;

    // Rotation from transform matrix.
    let rotation = getRotation(cm);
    if (rotation < 0) rotation += 360;

    // Decode PDF.js buggy marker strings.
    let decodedStr = item.str;
    if (decodedStr.includes(BUGGY_FONT_MARKER_CHECK)) {
      const tabularDecoded = tryDecodeTabularFigures(decodedStr);
      if (tabularDecoded) {
        decodedStr = tabularDecoded;
      } else {
        BUGGY_FONT_MARKER_REGEX.lastIndex = 0;
        decodedStr = decodedStr.replace(BUGGY_FONT_MARKER_REGEX, (_: string, charCode: string) =>
          String.fromCharCode(parseInt(charCode))
        );
      }
    }

    // Handle pipe-separated characters.
    if (decodedStr.includes("|")) {
      PIPE_PATTERN_REGEX.lastIndex = 0;
      const matches = [...decodedStr.matchAll(PIPE_PATTERN_REGEX)];
      if (matches.length > 0) {
        decodedStr = matches.map((m) => m[1]).join("");
      }
    }

    // Filter garbled text and keep targeted OCR regions.
    if (isGarbledFontOutput(decodedStr)) {
      garbledTextRegions.push({ x: left, y: top, width, height });
      continue;
    }

    decodedStr = stripControlChars(decodedStr);

    textItems.push({
      str: decodedStr,
      x: left,
      y: top,
      width,
      height,
      w: width,
      h: height,
      r: rotation,
      fontName: item.fontName,
      fontSize: Math.sqrt(item.transform[0] ** 2 + item.transform[1] ** 2),
    });
  }

  return {
    contractVersion: NORMALIZED_PAGE_CONTRACT_VERSION,
    width: viewportWidth,
    height: viewportHeight,
    textItems,
    garbledTextRegions: garbledTextRegions.length > 0 ? garbledTextRegions : undefined,
  };
}

function getRotation(transform: number[]): number {
  return Math.atan2(transform[1], transform[0]) * (180 / Math.PI);
}

function multiplyMatrices(m1: number[], m2: number[]): number[] {
  return [
    m1[0] * m2[0] + m1[2] * m2[1],
    m1[1] * m2[0] + m1[3] * m2[1],
    m1[0] * m2[2] + m1[2] * m2[3],
    m1[1] * m2[2] + m1[3] * m2[3],
    m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
    m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
  ];
}

function applyTransformation(
  point: { x: number; y: number },
  transform: number[]
): { x: number; y: number } {
  return {
    x: point.x * transform[0] + point.y * transform[2] + transform[4],
    y: point.x * transform[1] + point.y * transform[3] + transform[5],
  };
}

const BUGGY_FONT_MARKER_REGEX = /:->\|>_(\d+)_\d+_<\|<-:/g;
const BUGGY_FONT_MARKER_CHECK = ":->|>";
const PIPE_PATTERN_REGEX = /\s*\|([^|])\|\s*/g;

const TABULAR_FIGURES_MAPPINGS: Record<number, string>[] = [
  {
    17: "4",
    18: "6",
    19: "8",
    20: "5",
    21: "9",
    22: "7",
    23: "1",
    24: " ",
    25: ",",
    26: "+",
    27: "-",
    28: "3",
    29: "0",
    30: "2",
    31: ".",
    42: "*",
    150: "-",
  },
  {
    17: "+",
    18: "7",
    19: "-",
    20: "9",
    21: "6",
    22: "3",
    23: "1",
    24: " ",
    25: "8",
    26: "5",
    27: "4",
    28: "0",
    29: "2",
    30: ".",
    31: ",",
    42: "*",
    150: "-",
  },
];

function canDecodeAsAscii(glyphs: number[]): boolean {
  for (const g of glyphs) {
    if (!((g >= 32 && g <= 126) || g === 9 || g === 10 || g === 13)) {
      return false;
    }
  }
  return true;
}

function scoreNumberFormat(decoded: string): number {
  let score = 0;
  const digitCount = (decoded.match(/[0-9]/g) || []).length;
  score += digitCount * 2;
  if (/^\d{1,3}(,\d{3})*$/.test(decoded)) score += 5;
  if (/^\d+\.\d+$/.test(decoded)) score += 5;
  if (/^[*-]?\d/.test(decoded)) score += 2;
  if (/^\d+$/.test(decoded)) score += 3;
  if (/[.,]{2,}/.test(decoded)) score -= 10;
  if (/^[.,+]|[.,+]$/.test(decoded)) score -= 5;
  if (/,(?!\d{3}(?:[,.]|$))/.test(decoded)) score -= 3;
  if (/\.(?![0-9])/.test(decoded) && !decoded.endsWith(".")) score -= 3;
  return score;
}

function tryDecodeTabularFigures(str: string): string | null {
  if (!str.includes(BUGGY_FONT_MARKER_CHECK)) return null;

  const glyphs: number[] = [];
  let match;
  const regex = /:->\|>_(\d+)_\d+_<\|<-:/g;
  while ((match = regex.exec(str)) !== null) {
    glyphs.push(parseInt(match[1]));
  }
  if (glyphs.length === 0) return null;
  if (canDecodeAsAscii(glyphs)) return null;

  const tabularRange = glyphs.every(
    (g) => (g >= 17 && g <= 31) || g === 42 || g === 150 || g === 8 || g === 9 || g === 10
  );
  if (!tabularRange) return null;

  let bestResult: string | null = null;
  let bestScore = -Infinity;
  for (const mapping of TABULAR_FIGURES_MAPPINGS) {
    const decoded = glyphs.map((g) => mapping[g] || "").join("");
    const unmapped = glyphs.filter((g) => !mapping[g]).length;
    if (unmapped > 0) continue;
    const score = scoreNumberFormat(decoded);
    if (score > bestScore) {
      bestScore = score;
      bestResult = decoded;
    }
  }

  if (bestResult && bestScore > 0) return bestResult;
  return null;
}

function stripControlChars(str: string): string {
  let result = "";
  for (const char of str) {
    const code = char.charCodeAt(0);
    if (
      (code >= 0x00 && code <= 0x1f && code !== 0x09 && code !== 0x0a && code !== 0x0d) ||
      (code >= 0x80 && code <= 0x9f)
    ) {
      continue;
    }
    result += char;
  }
  return result;
}

function isGarbledFontOutput(str: string): boolean {
  if (str.length < 3) return false;

  let privateUseCount = 0;
  let arabicCount = 0;
  let latinExtendedCount = 0;
  let basicLatinLetterCount = 0;
  let suspiciousCount = 0;
  let controlCharCount = 0;
  let normalCharCount = 0;

  for (const char of str) {
    const code = char.charCodeAt(0);
    if (
      (code >= 0x00 && code <= 0x1f && code !== 0x09 && code !== 0x0a && code !== 0x0d) ||
      (code >= 0x80 && code <= 0x9f)
    ) {
      controlCharCount++;
    } else if (code >= 0xe000 && code <= 0xf8ff) {
      privateUseCount++;
    } else if (
      (code >= 0x600 && code <= 0x6ff) ||
      (code >= 0x750 && code <= 0x77f) ||
      (code >= 0x8a0 && code <= 0x8ff)
    ) {
      arabicCount++;
    } else if ((code >= 0x100 && code <= 0x24f) || (code >= 0x1e00 && code <= 0x1eff)) {
      latinExtendedCount++;
    } else if ((code >= 0x41 && code <= 0x5a) || (code >= 0x61 && code <= 0x7a)) {
      basicLatinLetterCount++;
      normalCharCount++;
    } else if (
      (code >= 0x700 && code <= 0x7ff) ||
      (code >= 0x800 && code <= 0x83f) ||
      (code >= 0xfff0 && code <= 0xffff) ||
      (code >= 0x2500 && code <= 0x25ff) ||
      (code >= 0x0300 && code <= 0x036f)
    ) {
      suspiciousCount++;
    } else if ((code >= 0x20 && code <= 0x7e) || code === 0x09 || code === 0x0a || code === 0x0d) {
      normalCharCount++;
    }
  }

  const totalChars = str.length;
  if (controlCharCount > 0 && controlCharCount > normalCharCount) return true;
  if (privateUseCount >= 2) return true;
  if (arabicCount >= 2 && latinExtendedCount >= 2) return true;
  if (suspiciousCount >= 3 || suspiciousCount > totalChars * 0.2) return true;
  if (latinExtendedCount > totalChars * 0.3 && basicLatinLetterCount < totalChars * 0.2) {
    return true;
  }
  if ((arabicCount >= 1 || suspiciousCount >= 1) && latinExtendedCount >= 3) return true;
  return false;
}
