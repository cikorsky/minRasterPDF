<p align="center">
  <img src="docs/assets/logo.png" width="144" alt="minRasterPDF logo" />
</p>

<h1 align="center">minRasterPDF</h1>

<p align="center">
  <strong>Cross-Platform Pure Rust PDF Rasterization &amp; Anti-Copy Compression Tool</strong><br/>
  Tauri v2 Desktop Workbench &bull; Single-Binary CLI &bull; Permissive Apache-2.0 License
</p>

<p align="center">
  <strong>English</strong> | <a href="README.zh-CN.md">简体中文</a>
</p>

---

`minRasterPDF` converts both native editable PDFs (exported from Word, PowerPoint, or WPS) and oversized image-based PDFs into crisp, compact anti-copy documents while keeping full multi-level bookmark trees intact across WeChat, web browsers, macOS Preview, and Adobe Acrobat.

## Why Dual-Route Pure Rust?

Conventional "print-to-image PDF" tools often bloat a 18 MiB report to 250+ MiB or crush small text, CAD dashed lines, and red official seals into blurry JPEG artifacts. `minRasterPDF` avoids both extremes with two specialized pure-Rust routes:

| Approach | Anti-Copy (`/Font = 0`) | Red Seals & Fine Text | Bookmarks Preserved | Typical Output Size | Cross-Platform Runtime |
| --- | --- | --- | --- | --- | --- |
| Raw Print-to-Image PDF | Yes | Blurry small text / heavy margins | Usually lost | ~100–250+ MiB | OS-dependent drivers |
| **`minRasterPDF` (`doc-mrc`)** | **Verified `0` fonts / `0` text** | **250 DPI 1-bit Mask + 155 DPI `4:4:4` BG** | **Full UTF-16BE tree** | **~57 KB/page** | Pure Rust + PDFium |
| **`minRasterPDF` (`ppt-adaptive`)** | **Verified `0` fonts / `0` text** | **SSIMULACRA2 MozJPEG vs `quantette` Indexed** | **Full UTF-16BE tree** | **-80% on media-rich decks** | Pure Rust + PDFium |

## System Architecture

![minRasterPDF System Architecture](docs/assets/architecture.png)

- **Desktop GUI (`src/` & `src-tauri/`) & CLI (`crates/cli/`)**: Horizontal 3-module Tauri v2 + React 19 workbench (PDF/folder drag-and-drop, persistent user settings, per-row route overrides, in-memory password unlock, live watermark canvas preview, CSV/JSON audit report export, and an interactive **1:1 Binary-IPC Split Compare** modal with real anti-copy font/text checks, keyboard shortcuts, and bookmark jump) paired with a single-binary CLI.
- **Orchestration & Safety Gate (`crates/core/src/pipeline.rs`, `src-tauri/src/commands.rs`)**: Process-wide PDFium mutex (`lock_pdfium`) + async IPC, bounded producer-consumer render/encode pipeline, zero-copy `StreamingPdfWriter` with atomic `.tmp -> rename` promotion, UTF-16BE + `NamedDestination` outline resolution, `max_edge_px` oversize guard, and hard `UNSAFE_OUTPUT_PATH` overwrite prevention.
- **Dual-Route Engines (`crates/core/`)**: Combines `pdfium-render` (annotations & seals enabled), pure-Rust O(N) morphology & Voronoi extension (`morph.rs`), `fax` CCITT4 / `flate2` 1-bit masks, `mozjpeg` + in-memory `ssimulacra2` search, `quantette` palette encoding, and dual-mode `ab_glyph` watermarks (zero-bloat shared `Overlay` SMask vs `BurnIn`).

## Technical Implementation Route

![minRasterPDF Technical Implementation Route](docs/assets/tech-route.png)

<details>
<summary>Expand Mermaid pipeline diagram</summary>

```mermaid
flowchart LR
    A["Input Native / Image PDF or Folder"] --> B["PDFium Render (Annotations & Seals On)"]
    B --> C{"Watermark Enabled?"}
    C -- "Yes" --> D["ab_glyph System CJK / ASCII -28 deg Tile"]
    D --> E
    C -- "No" --> E{"Route Selection"}
    E -- "doc-mrc (Docs & Reports)" --> F["250 DPI Mask (CCITT4/Flate) + 155 DPI Background"]
    E -- "ppt-adaptive (Slides)" --> G["Race MozJPEG (SSIM2) vs quantette Indexed"]
    F --> H["lopdf Zero-Font Assembly + UTF-16BE Bookmarks"]
    G --> H
    H --> I["Safe *_minraster.pdf Output + 1:1 Verify"]
```

</details>

## Real-World Benchmark (`--preset balanced`, Apple Silicon)

| Document Type | Original PDF | Naive 200 DPI Image PDF | **minRasterPDF Output** | Key Verification |
| --- | :---: | :---: | :---: | :--- |
| **Long Technical Proposal (593 pages)**<br>*10-page pure-Rust `doc-mrc` sample avg ~57 KB/page* | ~18 MiB | ~244 MiB | **~34–37 MiB** | `0` fonts, `0` text chars, `qpdf --check` PASS, red seals & thin lines crisp |
| **High-Res Presentation Deck (56 pages)**<br>*Full 56-page pure-Rust `ppt-adaptive` run* | 91.97 MiB | 37.42 MiB | **17.89 MiB** (-80.5% vs orig) | `0` fonts, `0` text chars, `qpdf --check` PASS, sampled `SSIMULACRA2 = 77.15–77.67` |

## Quick Start

### 1. Desktop App (`Tauri v2`)

Download the release bundle (macOS `.dmg` installer is `~5.9 MiB` with PDFium embedded) or build from source:

```bash
./scripts/fetch-pdfium.sh        # Auto-detects mac-arm64 / mac-x64 / linux-x64 / linux-arm64 / win-x64
pnpm install
pnpm run dev:desktop             # Launch Tauri v2 workbench in dev mode
pnpm run build:release           # Build .app / .dmg / .msi / .AppImage
```

Desktop highlights:
- Drag & drop native PDFs, bloated raster PDFs, or entire folders directly into the queue.
- Open the source directory of any imported item with one click (`Source`), or jump straight to output folders and 1:1 zoomed split previews (`Fit` / `100%` / `200%`) after completion.
- Burn subtle CJK and English anti-leak watermarks using local system fonts.

### 2. CLI (`minrasterpdf`)

```bash
# Build Release CLI & check environment
cargo build --release -p minrasterpdf-cli
./target/release/minrasterpdf doctor

# Auto-detect route (landscape slides -> ppt-adaptive, portrait docs -> doc-mrc)
./target/release/minrasterpdf compress input.pdf -o output_minraster.pdf

# Specify preset (screen | balanced | print) and CJK/ASCII watermark
./target/release/minrasterpdf compress input.pdf -o output.pdf --preset screen --watermark "INTERNAL COPY"

# Recursive directory batch processing
./target/release/minrasterpdf batch ./raw_pdfs -o ./protected_pdfs --preset balanced

# Verify 0 fonts, 0 extractable text, bookmarks, and SSIMULACRA2 score
./target/release/minrasterpdf verify input.pdf output_minraster.pdf
```

### CLI Commands Reference

| Subcommand | Purpose | Key Options |
| --- | --- | --- |
| `compress` | Compress a single PDF via MRC or Adaptive route | `--mode`, `--preset`, `--mask-codec`, `--watermark`, `--watermark-mode`, `--watermark-strength`, `--watermark-density`, `--password`, `--pages`, `--save-raster`, `--drop-bookmarks`, `--json` |
| `rasterize` | Export a standard fixed-DPI JPEG baseline PDF | `--dpi`, `--quality`, `--watermark`, `--drop-bookmarks` |
| `batch` | Recursively compress all PDFs in a folder | `--output-dir`, `--mode`, `--preset`, `--mask-codec`, `--workers`, `--watermark`, `--watermark-mode`, `--watermark-strength`, `--watermark-density`, `--password`, `--report` |
| `verify` | Audit zero fonts, zero text, outlines, and SSIMULACRA2 | `--pages`, `--dpi`, `--password`, `--report-csv`, `--json` |
| `doctor` | Inspect PDFium path, external `jbig2`, and CPU threads | — |

## Using with AI Agents (Any OS, No Desktop App Required)

On **Windows, Linux, WSL, or headless servers** without a prebuilt desktop installer, users do **not** need Node.js, pnpm, or Tauri WebView dependencies. Any AI coding agent (Claude Code, Codex, Cursor, Antigravity, etc.) can bootstrap the Pure Rust CLI in two commands and handle PDFs end-to-end.

Agent-ready docs bundled in this repository:
- Repository agent instructions: [AGENTS.md](AGENTS.md)
- Reusable Agent Skill: [skills/minrasterpdf/SKILL.md](skills/minrasterpdf/SKILL.md)

### 1. Copy-Paste Prompt for Your AI Agent

```text
Clone https://github.com/cikorsky/minRasterPDF.git and follow AGENTS.md and skills/minrasterpdf/SKILL.md to set up the headless CLI (run ./scripts/fetch-pdfium.sh on macOS/Linux or .\scripts\fetch-pdfium.ps1 in Windows PowerShell). Then process <INPUT_PDF_OR_FOLDER> using --preset balanced, add a light overlay watermark ("INTERNAL COPY" with --watermark-mode overlay), preserve all bookmarks, write to *_minraster.pdf without touching source files, and run verify --json to confirm 0 fonts, 0 extractable text, and SSIMULACRA2 scores before reporting the results.
```

### 2. Zero-GUI Cross-Platform Bootstrap

```bash
# macOS / Linux
git clone https://github.com/cikorsky/minRasterPDF.git && cd minRasterPDF
./scripts/fetch-pdfium.sh
cargo build --release -p minrasterpdf-cli
./target/release/minrasterpdf doctor
```

```powershell
# Windows (PowerShell)
git clone https://github.com/cikorsky/minRasterPDF.git; Set-Location minRasterPDF
.\scripts\fetch-pdfium.ps1
cargo build --release -p minrasterpdf-cli
.\target\release\minrasterpdf.exe doctor
```

### 3. Machine-Readable Contract & Exit Codes

- **Structured JSON / CSV**: Pass `--json` to `compress` / `verify`, and `--report report.json` (or `.csv`) to `batch` for deterministic parsing.
- **Deterministic Exit Codes (`verify`)**: `0` = verified (`font_objects_count == 0` and `extracted_text_chars == 0`), `1` = runtime / I/O / password error, `2` = anti-copy gate failed.
- **Zero-Bloat Default Watermark**: Prefer `--watermark-mode overlay` (single shared `/SMask`) so multi-page reports keep minimal size.

## Troubleshooting

1. **Why did a pure-text editable PDF grow slightly when converted to an image PDF?** Text-only vector PDFs store compact font instructions (~15–30 KB/page), whereas rasterizing them at 250 DPI produces ~60–80 KB/page of lossless masks and images. By contrast, bloated image-based PDFs and media-heavy slide decks usually shrink by 70%–85%.
2. **`PDFium Missing` on first source run**: Run `./scripts/fetch-pdfium.sh` to download the platform `libpdfium` binary into `src-tauri/resources/libs/`, or set `PDFIUM_LIB_PATH`.
3. **Will source PDFs ever be overwritten?** No. Both the CLI and desktop Rust backend validate canonical output paths and abort with `UNSAFE_OUTPUT_PATH` if an output matches any input file.

## Privacy & Open-Source Licensing

- **100% Local Offline Processing**: All PDF rendering, compression, watermarking, and visual comparisons run strictly on your device. No document data is ever sent to any external server.
- **Permissive Apache-2.0 Stack**: Licensed under [Apache License 2.0](LICENSE) with zero GPL/AGPL dependencies (`pdfium-render` MIT/Apache-2.0, `lopdf` MIT, `mozjpeg` IJG, `ssimulacra2` BSD-2-Clause, `quantette` MIT/Apache-2.0, `fax` MIT, `ab_glyph` Apache-2.0).

## Development, Packaging & Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md), and package distribution templates under `docs/packaging/` (Homebrew Cask & Windows Winget).

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
pnpm run typecheck && pnpm run test:web && pnpm run build
```
