# Changelog

All notable changes to `minRasterPDF` will be documented in this file.

## [0.2.1] - 2026-12-12

### Added
- **Desktop Drag & Drop Import**: Added native Tauri v2 `onDragDropEvent` handling for dropping `.pdf` files and folders directly into the workbench, with recursive backend scanning (`collect_pdf_inputs`) and dedicated Add Files / Add Folder triggers.
- **Anti-Aliased CJK & ASCII Watermarks**: Integrated `ab_glyph` (Apache-2.0) to load cross-platform system fonts and render subtle `-28°` anti-aliased diagonal watermarks with Chinese/English support and built-in 5×7 ASCII fallback.
- **1:1 Visual Inspection Upgrades**: Added direct page-jump input, `Fit / 100% / 200%` pixel-aligned zoom modes, and mouse-drag split slider inside `SplitCompareModal`.
- **Open-Source Visual Assets & Repo Link**: Added project logo, bilingual system architecture & technical implementation route diagrams under `docs/assets/`, synced app icons, and added a scoped GitHub repository icon button in the desktop topbar.
- **Documentation & Governance**: Added `README.zh-CN.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, and `.editorconfig`.

### Changed
- **Horizontal Google-Style Layout**: Reorganized the desktop UI from a side split into a clear top-to-bottom workflow (`Title Topbar -> Top Settings -> Full-Width Import & Queue Table -> Sticky Bottom Output & Execute Bar`).
- **Clear Queue Metrics & Actions**: Split `Source Size`, `Output Size`, and `Ratio` into dedicated tabular columns; added viewport-aware hover tooltips for long filenames/paths; enabled one-click source folder reveal on every row by default.
- **Bundle Identifier**: Updated Tauri `identifier` to `io.github.cikorsky.minrasterpdf`.

### Fixed
- **1:1 Compare IPC Mismatch**: Aligned `render_compare_pair` Rust parameter (`page_number`) and TypeScript caller (`pageNumber`) to fix `missing required key page1based`.
- **CJK Watermark Glyph Boxes**: Fixed missing CJK characters falling back to empty boxes.

## [0.2.0] - 2026-12-12

### Added
- **Pure Rust Engine (`crates/core`)**: Initial Pure Rust + PDFium + MozJPEG + SSIMULACRA2 + `quantette` + `fax` + `lopdf` implementation with Document MRC (`doc-mrc`) and PPT Adaptive (`ppt-adaptive`) routes, outline bookmark preservation, and zero-font anti-copy verification.
- **CLI & Tauri v2 Desktop Workbench**: Added `minrasterpdf` CLI (`compress` / `rasterize` / `batch` / `verify` / `doctor`) and Tauri v2 + React 19 + TypeScript GUI.
- **Cross-Platform Tooling**: Added Apache-2.0 `LICENSE`, `scripts/fetch-pdfium.sh`, and multi-OS `.github/workflows/ci.yml`.
