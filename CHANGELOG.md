# Changelog

All notable changes to `minRasterPDF` will be documented in this file.

## [0.4.0] - 2026-12-12

### Added
- **Streaming PDF 1.5 Writer (`StreamingPdfWriter`)**: Writes pages directly to disk via buffered staging `.minraster.tmp` files and promotes outputs atomically via `sync_data` + `rename`, slashing peak memory for 1,000+ page documents and preventing partial/corrupted outputs.
- **Password-Protected PDF Support**: Added `CoreError::PasswordRequired`, `--password` flags on CLI (`compress` / `batch` / `verify`), and in-memory unlock prompts in the desktop queue (passwords are never persisted to disk).
- **Enhanced Outline Resolution**: `extract_toc_with_fallback` resolves `NamedDestination` outline items via `lopdf` `/Names -> /Dests` when PDFium returns unresolved page indices.
- **Batch Audit Reports & Packaging Templates**: Added `--report` / `--report-csv` CLI exports, desktop one-click CSV/JSON quality report export (`save_report_file`), and cross-platform Homebrew/Winget templates under `docs/packaging/`.

## [0.3.0] - 2026-12-12

### Added
- **Bounded Producer-Consumer Pipeline**: Overlaps PDFium page rendering and Rayon parallel encoding using a bounded `sync_channel`, reducing peak RAM usage and eliminating render/encode idle bubbles.
- **Dual-Mode Zero-Bloat Watermarks**:
  - Added `WatermarkMode::Overlay` (default): builds one compact shared 8-bit grayscale `/SMask` + `/ExtGState` XObject reused across all pages with near-zero size overhead and zero MRC mask interference.
  - Kept `WatermarkMode::BurnIn` with MRC white-bleaching guard, plus configurable `Light/Medium/Strong` strength and `Sparse/Normal/Dense` density.
  - Added live HTML5 Canvas `WatermarkPreview` card in desktop settings.
- **Desktop Batch Productivity & Inspection**:
  - Per-row compression route override (`Global / Doc MRC / PPT Adaptive`), single-file fault isolation (`Retry Failed` button), direct `Open PDF` output launcher (`open_output_file` whitelist), custom filename suffix, nested folder tree preservation (`preserve_dir_tree`), live ETA estimation, and total batch size summary.
  - Binary IPC compare transport (`render_compare_pair_bin`) using `Blob` URLs, keyboard shortcuts (`ArrowLeft`/`ArrowRight`, `+`/`-`, `Esc`), and bookmark outline chapter quick-jump inside `SplitCompareModal`.

## [0.2.2] - 2026-12-12

### Added & Fixed
- **Process-Wide PDFium Mutex & Async Commands**: Added `lock_pdfium()` serialization and converted `inspect_pdfs` / compare commands to async `spawn_blocking`, preventing cross-thread PDFium races during concurrent imports and previews.
- **Real Anti-Copy Verification Badge**: `SplitCompareModal` now displays live structural verification counts (`font_objects_count`, `extracted_text_chars`) measured from the actual compressed PDF.
- **Source Origin Classification & Oversized Sheet Guard**: Added `is_vector_source` detection (`Vector` vs `Image PDF` tags with average KB/page tooltip explanations) and `max_edge_px = 4800` scaling guard to prevent OOM on giant A0/A1 drawings.
- **Settings Persistence & Installer Slimming**: Persisted desktop workbench preferences cleanly in `localStorage` with one-click `Reset Defaults`; quantized `.iconset` layers to bring `icon.icns` down to `~125 KB`.
- **Safe Cancellation**: Cancellation now discards only staging `.tmp` files and never deletes previously valid output PDFs.

## [0.2.1] - 2026-12-12

### Added
- **Desktop Drag & Drop Import**: Native Tauri v2 `onDragDropEvent` handling for `.pdf` files and folders with recursive backend scanning.
- **Anti-Aliased CJK & ASCII Watermarks**: `ab_glyph` cross-platform system font loader rendering `-28°` anti-aliased tiles.
- **1:1 Visual Inspection & Open-Source Assets**: Direct page jump, `Fit / 100% / 200%` aligned zoom, mouse-drag split slider, GitHub topbar link, dual-language architecture/route diagrams, `README.zh-CN.md`, and `CONTRIBUTING.md`.

### Fixed
- Aligned `render_compare_pair` (`page_number` / `pageNumber`) IPC parameter mapping and fixed CJK watermark glyph fallback.

## [0.2.0] - 2026-12-12

### Added
- Initial Pure Rust core (`pdfium-render` + `mozjpeg` + `ssimulacra2` + `quantette` + `fax` + `lopdf`), CLI, and Tauri v2 desktop app under Apache-2.0.
