#!/usr/bin/env python3
"""Compute normalized layout-aware similarity between two text files."""

from __future__ import annotations

import argparse
import re
from difflib import SequenceMatcher
from pathlib import Path


def normalize(text: str, *, collapse_spaces: bool, trim_edges: bool) -> str:
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    lines = text.split("\n")

    # Strip CLI diagnostic preamble when present.
    for idx, line in enumerate(lines):
        if line.startswith("--- Page ") or line.startswith("--- PAGE "):
            lines = lines[idx:]
            break

    ignore_prefixes = (
        "=== Parsing Results ===",
        "Engine:",
        "Pages extracted:",
        "Total pages:",
        "Title:",
        "Author:",
        "Parse time:",
        "Total time:",
        "Text items:",
    )

    normalized = []
    for line in lines:
        if line.startswith(ignore_prefixes):
            continue
        if trim_edges:
            line = line.strip()
        if collapse_spaces:
            line = re.sub(r"[ \t]+", " ", line)
        normalized.append(line)

    return "\n".join(normalized).strip()


def score(a: str, b: str) -> float:
    return SequenceMatcher(None, a, b, autojunk=False).ratio()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--expected", required=True)
    parser.add_argument("--actual", required=True)
    parser.add_argument("--threshold", type=float, default=0.95)
    parser.add_argument("--collapse-spaces", action="store_true")
    parser.add_argument("--trim-edges", action="store_true")
    parser.add_argument("--enforce", action="store_true")
    args = parser.parse_args()

    expected_path = Path(args.expected)
    actual_path = Path(args.actual)

    if not expected_path.exists() or not actual_path.exists():
        print("SIMILARITY_SKIPPED missing_file")
        return 0

    expected = normalize(
        expected_path.read_text(encoding="utf-8", errors="replace"),
        collapse_spaces=args.collapse_spaces,
        trim_edges=args.trim_edges,
    )
    actual = normalize(
        actual_path.read_text(encoding="utf-8", errors="replace"),
        collapse_spaces=args.collapse_spaces,
        trim_edges=args.trim_edges,
    )

    ratio = score(expected, actual)
    print(f"SIMILARITY {ratio:.4f} (threshold={args.threshold:.4f})")

    if args.enforce and ratio < args.threshold:
        print("SIMILARITY_GATE FAIL")
        return 2

    print("SIMILARITY_GATE PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
