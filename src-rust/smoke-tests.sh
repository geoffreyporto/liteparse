#!/bin/bash
#
# Smoke tests for LiteParse PDF extraction
# Tests all parameter combinations for comprehensive validation
#

set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Configuration
PDF="/Volumes/Backup/Projects/src/heyzify/tools/liteparse/src-rust/docs/01-Dummie-VEC-jul_ago 20252.pdf"
BINARY="./target/release/liteparse"
RESULTS_DIR="./smoke-test-results"
TIMESTAMP=$(date +%Y%m%d_%H%M%S)
REPORT="$RESULTS_DIR/smoke-test-report-$TIMESTAMP.txt"
BLOCK_REFERENCE_DEFAULT="/Volumes/Backup/Projects/src/heyzify/agentic-platform/agentic-core/output/reports/zeroclaw_restate_portkey_dashscope_ocr/oficial/1/restate_portkey_dashscope_json_1773685424-e9eb3700/block-0001.source.txt"
BLOCK_REFERENCE="${BLOCK_REFERENCE_PATH:-$BLOCK_REFERENCE_DEFAULT}"
ENFORCE_LAYOUT_GATE="${ENFORCE_LAYOUT_GATE:-0}"
PDFIUM_LIB_DEFAULT="/Volumes/Backup/Projects/src/heyzify/agentic-platform/agentic-core/.venv-onnx/lib/python3.13/site-packages/pypdfium2_raw/libpdfium.dylib"
if [ -z "${LITEPARSE_PDFIUM_LIB_PATH:-}" ] && [ -f "$PDFIUM_LIB_DEFAULT" ]; then
  export LITEPARSE_PDFIUM_LIB_PATH="$PDFIUM_LIB_DEFAULT"
fi

# Create results directory
mkdir -p "$RESULTS_DIR"

# Initialize report
{
  echo "============================================"
  echo "LiteParse Smoke Tests Report"
  echo "============================================"
  echo "Timestamp: $(date)"
  echo "PDF File: $PDF"
  echo "Binary: $BINARY"
  echo ""
} | tee "$REPORT"

# Helper functions
test_count=0
pass_count=0
fail_count=0

run_test() {
  local test_name="$1"
  local command="$2"
  local output_file="$3"

  ((test_count++))

  echo -e "${BLUE}[Test $test_count]${NC} $test_name..."

  if eval "$command" > "$output_file" 2>&1; then
    ((pass_count++))
    echo -e "${GREEN}✓ PASS${NC}" | tee -a "$REPORT"
    local file_size=$(stat -f%z "$output_file" 2>/dev/null || stat -c%s "$output_file" 2>/dev/null || echo "?")
    echo "  Output: $output_file ($file_size bytes)" | tee -a "$REPORT"
  else
    ((fail_count++))
    echo -e "${RED}✗ FAIL${NC}" | tee -a "$REPORT"
    echo "  Error output saved to: $output_file" | tee -a "$REPORT"
  fi
  echo "" | tee -a "$REPORT"
}

# Check if binary exists
if [ ! -f "$BINARY" ]; then
  echo -e "${YELLOW}Building release binary...${NC}"
  cargo build --release --bin liteparse 2>&1 | tee -a "$REPORT"
fi

# Verify PDF exists
if [ ! -f "$PDF" ]; then
  echo -e "${RED}Error: PDF file not found: $PDF${NC}" | tee -a "$REPORT"
  exit 1
fi

echo -e "${BLUE}Starting smoke tests...${NC}\n"

# Test 1: Basic parsing (all pages, JSON format)
run_test "Basic parsing (all pages, JSON)" \
  "$BINARY \"$PDF\" --format json" \
  "$RESULTS_DIR/test-01-all-pages-json.json"

# Test 2: All pages, text format
run_test "All pages (text format)" \
  "$BINARY \"$PDF\" --format text" \
  "$RESULTS_DIR/test-02-all-pages-text.txt"

# Test 3: Single page (first page only)
run_test "Single page extraction (page 1)" \
  "$BINARY \"$PDF\" --max-pages 1 --format json" \
  "$RESULTS_DIR/test-03-single-page.json"

# Test 4: Limited pages (first 3 pages)
run_test "Limited pages extraction (first 3)" \
  "$BINARY \"$PDF\" --max-pages 3 --format json" \
  "$RESULTS_DIR/test-04-first-3-pages.json"

# Test 5: Limited pages, text format
run_test "Limited pages (first 2, text format)" \
  "$BINARY \"$PDF\" --max-pages 2 --format text" \
  "$RESULTS_DIR/test-05-first-2-pages-text.txt"

# Test 6: Target pages specification (range)
run_test "Target pages (range 1-3)" \
  "$BINARY \"$PDF\" --target-pages 1-3 --format json" \
  "$RESULTS_DIR/test-06-target-range-1-3.json"

# Test 7: Target pages specification (mixed)
run_test "Target pages (mixed 1,3,5)" \
  "$BINARY \"$PDF\" --target-pages 1,3,5 --format json" \
  "$RESULTS_DIR/test-07-target-mixed.json"

# Test 8: Target pages, text format
run_test "Target pages (1-2, text format)" \
  "$BINARY \"$PDF\" --target-pages 1-2 --format text" \
  "$RESULTS_DIR/test-08-target-1-2-text.txt"

# Test 9: Last pages
run_test "Last pages extraction (pages 6-8)" \
  "$BINARY \"$PDF\" --target-pages 6-8 --format json" \
  "$RESULTS_DIR/test-09-last-pages.json"

# Test 10: Single target page
run_test "Single target page (page 4)" \
  "$BINARY \"$PDF\" --target-pages 4 --format json" \
  "$RESULTS_DIR/test-10-page-4.json"

# Test 11: With max-pages and target-pages combined
run_test "Max and target pages (max 5, target 1,3,5)" \
  "$BINARY \"$PDF\" --max-pages 5 --target-pages 1,3,5 --format json" \
  "$RESULTS_DIR/test-11-max-and-target.json"

# Test 12: Larger extraction (all pages, text)
run_test "Full extraction (all pages, text)" \
  "$BINARY \"$PDF\" --format text" \
  "$RESULTS_DIR/test-12-full-text.txt"

# Test 13: Complex target specification
run_test "Complex target pages (1-2,4,6-7)" \
  "$BINARY \"$PDF\" --target-pages 1-2,4,6-7 --format json" \
  "$RESULTS_DIR/test-13-complex-target.json"

# First-page text sample for layout similarity baseline
run_test "First page (text format, layout baseline)" \
  "$BINARY \"$PDF\" --max-pages 1 --format text" \
  "$RESULTS_DIR/test-15-first-page-text.txt"

# Optional layout similarity gate against block reference
echo -e "${BLUE}[Layout Gate]${NC} Comparing test-05 output vs block reference..."
if [ -f "$BLOCK_REFERENCE" ]; then
  similarity_cmd="python3 ./scripts/layout_similarity.py --expected \"$BLOCK_REFERENCE\" --actual \"$RESULTS_DIR/test-15-first-page-text.txt\" --trim-edges"
  if [ "$ENFORCE_LAYOUT_GATE" = "1" ]; then
    similarity_cmd="$similarity_cmd --enforce --threshold 0.95"
  fi

  if eval "$similarity_cmd" | tee -a "$REPORT"; then
    echo "  Layout similarity check completed" | tee -a "$REPORT"
  else
    echo "  Layout similarity check failed" | tee -a "$REPORT"
    if [ "$ENFORCE_LAYOUT_GATE" = "1" ]; then
      ((fail_count++))
    fi
  fi
else
  echo "  Skipped: reference block file not found at $BLOCK_REFERENCE" | tee -a "$REPORT"
fi
echo "" | tee -a "$REPORT"

# Test 14: Invalid file handling (should fail with error message)
echo -e "${BLUE}[Test $((test_count + 1))]${NC} Error handling (nonexistent file)..."
((test_count++))

if ! "$BINARY" /nonexistent/file.pdf --format json > "$RESULTS_DIR/test-14-invalid-file.txt" 2>&1; then
  # Expected to fail - check if error message is present
  if grep -q "File not found" "$RESULTS_DIR/test-14-invalid-file.txt"; then
    ((pass_count++))
    echo -e "${GREEN}✓ PASS${NC}" | tee -a "$REPORT"
    echo "  Expected error handled correctly" | tee -a "$REPORT"
  else
    ((fail_count++))
    echo -e "${RED}✗ FAIL${NC}" | tee -a "$REPORT"
    echo "  Error message not as expected" | tee -a "$REPORT"
  fi
else
  ((fail_count++))
  echo -e "${RED}✗ FAIL${NC}" | tee -a "$REPORT"
  echo "  Command should have failed for nonexistent file" | tee -a "$REPORT"
fi
echo "" | tee -a "$REPORT"

echo ""
echo "============================================" | tee -a "$REPORT"
echo "Test Summary" | tee -a "$REPORT"
echo "============================================" | tee -a "$REPORT"
echo "Total tests: $test_count" | tee -a "$REPORT"
echo -e "Passed: ${GREEN}$pass_count${NC}" | tee -a "$REPORT"
echo -e "Failed: ${RED}$fail_count${NC}" | tee -a "$REPORT"
echo "" | tee -a "$REPORT"

if [ $fail_count -eq 0 ]; then
  echo -e "${GREEN}✓ All smoke tests passed!${NC}" | tee -a "$REPORT"
  exit 0
else
  echo -e "${RED}✗ Some tests failed. See report for details.${NC}" | tee -a "$REPORT"
  exit 1
fi
