# AGENTS.md

Instructions for AI coding / CLI agents operating `minRasterPDF` on **macOS, Linux, or Windows** (including environments without the Tauri desktop GUI).

## Project Role
`minRasterPDF` converts native editable PDFs (from Word / PowerPoint / WPS) and bloated raster PDFs into compact, zero-font anti-copy image PDFs while preserving multi-level UTF-16BE bookmarks. All processing runs 100% locally offline via Pure Rust + PDFium.

## Zero-GUI Headless Bootstrap (CLI Only)

Agents do **not** need Node.js, pnpm, or Tauri system WebView libraries to run PDF compression. Only Rust (`cargo`) and `libpdfium` are required:

### macOS / Linux
```bash
./scripts/fetch-pdfium.sh
cargo build --release -p minrasterpdf-cli
./target/release/minrasterpdf doctor
```

### Windows (PowerShell)
```powershell
.\scripts\fetch-pdfium.ps1
cargo build --release -p minrasterpdf-cli
.\target\release\minrasterpdf.exe doctor
```

## Machine-Readable CLI Contract

Always prefer `--json` or `--report` so outputs can be parsed deterministically without scraping human text.

1. **Single PDF compression**:
   ```bash
   minrasterpdf compress <INPUT.pdf> -o <OUTPUT_minraster.pdf> \
     [--mode auto|doc-mrc|ppt-adaptive] \
     [--preset screen|balanced|print] \
     [--watermark "TEXT" --watermark-mode overlay --watermark-strength light --watermark-density normal] \
     --json
   ```
2. **Recursive folder batch compression + audit CSV/JSON**:
   ```bash
   minrasterpdf batch <INPUT_DIR> -o <OUTPUT_DIR> --preset balanced --report report.json
   ```
3. **Mandatory Anti-Copy & Quality Verification**:
   ```bash
   minrasterpdf verify <ORIG.pdf> <COMPRESSED.pdf> --json
   ```
   - Exit code `0`: verified (`font_objects_count == 0` AND `extracted_text_chars == 0`).
   - Exit code `1`: I/O, PDFium, password, or invalid path error.
   - Exit code `2`: anti-copy check failed (fonts or extractable text still present).

## Hard Safety Rules for Agents

- **Never overwrite source PDFs**: Always write to a distinct `_minraster.pdf` path or separate output directory (the Rust core also enforces `UNSAFE_OUTPUT_PATH`).
- **Default watermark mode**: When asked for a watermark, always prefer `--watermark-mode overlay` (default) to keep multi-page file sizes minimal without triggering MRC background expansion; use `burn-in` only when tamper-proof pixel baking is explicitly requested.
- **Keep passwords private**: If a user supplies `--password`, never echo it into logs, reports, or commits.
- **Use `verify --json` before reporting success**: Always confirm `font_objects_count == 0`, `extracted_text_chars == 0`, `comp_bookmarks`, and `page_results[].ssim2` from tool output.
