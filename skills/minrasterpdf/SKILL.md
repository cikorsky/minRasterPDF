---
name: minrasterpdf
description: Compress and anti-copy protect PDFs (Word/PPT/WPS native PDFs or oversized scanned/image PDFs) locally via Pure Rust CLI on macOS, Linux, and Windows without needing the desktop GUI. Use when asked to convert PDFs to uncopyable image PDFs, compress large image PDFs while keeping bookmarks and red seals sharp, add CJK/ASCII watermarks, or verify zero-font/zero-text compliance.
---

# minRasterPDF Agent Skill

Operate `minRasterPDF` end-to-end as a zero-GUI, cross-platform CLI pipeline (`crates/cli`).

## Workflow

1. **Bootstrap Binary & PDFium (First Run Only)**:
   - Check if `./target/release/minrasterpdf` (or `minrasterpdf.exe`) exists.
   - If missing or `doctor` reports missing PDFium:
     - macOS / Linux: `./scripts/fetch-pdfium.sh && cargo build --release -p minrasterpdf-cli`
     - Windows PowerShell: `.\scripts\fetch-pdfium.ps1; cargo build --release -p minrasterpdf-cli`
   - Run `minrasterpdf doctor` to confirm `PDFium Library` is resolved and check CPU threads.

2. **Choose Route & Preset**:
   - Let `--mode auto` decide per document unless overridden:
     - Proposals, contracts, technical specs, scanned docs (with seals/small text): `doc-mrc`
     - Slide decks, brochures, UI screenshots: `ppt-adaptive`
   - Default to `--preset balanced` (`screen` for minimal size / chat transfer, `print` for archival fidelity).
   - If adding a watermark (CJK or ASCII), use `--watermark "<text>" --watermark-mode overlay` so 1 shared zero-font `/SMask` serves the entire document with near-zero bloat.

3. **Execute Safely (Never Overwrite Source)**:
   - Single file:
     ```bash
     ./target/release/minrasterpdf compress input.pdf -o input_minraster.pdf --preset balanced --json
     ```
   - Directory batch (with structured CSV or JSON audit):
     ```bash
     ./target/release/minrasterpdf batch ./input_dir -o ./output_dir --preset balanced --report ./output_dir/report.json
     ```
   - For encrypted PDFs, pass `--password <PWD>` (never print or log the password).

4. **Verify Anti-Copy & Perceptual Quality**:
   - Run:
     ```bash
     ./target/release/minrasterpdf verify input.pdf input_minraster.pdf --json
     ```
   - Confirm:
     - Exit code `0`
     - `font_objects_count == 0`
     - `extracted_text_chars == 0`
     - `comp_bookmarks` matches `orig_bookmarks` (unless `--drop-bookmarks` was passed)
     - `page_results[].ssim2` meets visual target (typically `>= 74` balanced / `>= 82` print).

5. **Report Exact Evidence**:
   - Present original size, output size, compression delta, average KB/page, bookmark count preserved, `0 fonts / 0 text` verification, and sampled `SSIMULACRA2` scores.
   - Note if a pure-text vector PDF grew modestly when rasterized at 250 DPI (typically ~60–80 KB/page) vs large savings on scanned/PPT PDFs.
