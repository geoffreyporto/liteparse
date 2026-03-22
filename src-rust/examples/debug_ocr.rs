use liteparse_rust::engines::{PdfEngine, PdfInput, PdfiumEngine};
use liteparse_rust::processing::detect_ocr_regions;

fn main() {
    let pdf_path = "./docs/01-Dummie-VEC-jul_ago 20252.pdf";

    let engine = PdfiumEngine::new().expect("PDFium not found");
    let input = PdfInput::from_path(pdf_path);
    let doc = engine.load_document(&input).expect("Failed to load PDF");

    let pages = doc.extract_all_pages(Some(1), None).expect("Failed to extract");
    let page = &pages[0];

    eprintln!("Page 1: {}x{} ({} text items)", page.width, page.height, page.text_items.len());

    let regions = detect_ocr_regions(page, 0.15);
    eprintln!("Sparse regions detected: {}", regions.len());

    for (i, region) in regions.iter().enumerate() {
        eprintln!(
            "  Region {}: x={:.0} y={:.0} w={:.0} h={:.0} density={:.3}",
            i, region.bbox.x, region.bbox.y, region.bbox.width, region.bbox.height, region.text_density
        );
    }

    // Render
    let pdfium = PdfiumEngine::bind_pdfium_static().expect("PDFium bind failed");
    let pdf_doc = pdfium
        .load_pdf_from_file(pdf_path, None)
        .expect("Load failed");
    let pdf_page = pdf_doc.pages().get(0).expect("Page 0 failed");

    match PdfiumEngine::render_page_to_png(&pdf_page, 150) {
        Ok((png_data, w, h)) => {
            eprintln!("Rendered page: {}x{} ({} bytes PNG)", w, h, png_data.len());
            std::fs::write("./smoke-test-results/debug_page1.png", &png_data)
                .expect("Write failed");

            // Run tesseract
            let output = std::process::Command::new("tesseract")
                .arg("./smoke-test-results/debug_page1.png")
                .arg("./smoke-test-results/debug_page1_ocr")
                .arg("-l")
                .arg("eng")
                .arg("--dpi")
                .arg("150")
                .arg("tsv")
                .output()
                .expect("Tesseract failed");

            if output.status.success() {
                let tsv = std::fs::read_to_string("./smoke-test-results/debug_page1_ocr.tsv")
                    .expect("Read TSV failed");
                let lines: Vec<&str> = tsv.lines().collect();
                eprintln!("Tesseract output: {} lines", lines.len());

                let scale = 150.0 / 72.0;
                let y_min = (570.0 * scale) as i32;
                let y_max = (710.0 * scale) as i32;
                let x_max = (280.0 * scale) as i32;

                eprintln!(
                    "\nOCR words in image zone (y_px={}-{}, x_px<{}):",
                    y_min, y_max, x_max
                );
                for line in lines.iter().skip(1) {
                    let cols: Vec<&str> = line.split('\t').collect();
                    if cols.len() >= 12 {
                        let level: i32 = cols[0].parse().unwrap_or(0);
                        if level == 5 {
                            let y: i32 = cols[7].parse().unwrap_or(0);
                            let x: i32 = cols[6].parse().unwrap_or(0);
                            let text = cols[11].trim();
                            if y >= y_min && y <= y_max && x < x_max && !text.is_empty() {
                                let conf: f64 = cols[10].parse().unwrap_or(0.0);
                                eprintln!("  x={} y={} conf={:.0} text=\"{}\"", x, y, conf, text);
                            }
                        }
                    }
                }
            } else {
                eprintln!(
                    "Tesseract failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
        Err(e) => eprintln!("Render failed: {e}"),
    }
}
