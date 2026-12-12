# 更新日志 / Changelog

本文件记录 `minRasterPDF` 各版本的全部核心变更（简体中文说明在前，英文说明在后）。  
All notable changes to `minRasterPDF` are documented in this file (Simplified Chinese followed by English).

---

## [0.4.0] - 2026-12-12

### 简体中文
- **零拷贝流式 PDF 1.5 写入与原子落盘（`StreamingPdfWriter`）**：逐页将压缩后的图像与掩码字节直接写入同目录临时文件 `.minraster.tmp`，写出后立即释放内存；完成后通过 `sync_data` + 原子 `rename` 提升为正式文件，大幅降低千页文档峰值内存并彻底避免中断产生半成品。
- **支持加密 PDF 解锁**：新增 `CoreError::PasswordRequired` 错误类型、CLI `--password` 参数，以及桌面端队列行内密码解锁弹窗（密码仅保存在当次内存会话中，不落盘）。
- **`NamedDestination` 书签补全**：新增 `extract_toc_with_fallback`，当 PDFium 无法解析部分跳转目标时自动使用 `lopdf` 读取 `/Names -> /Dests` 名称字典还原准确页码。
- **批量质检报告导出与跨平台分发模板**：CLI 新增 `--report` / `--report-csv` 导出，桌面端支持一键导出 CSV / JSON 质检报告（`save_report_file`）；在 `docs/packaging/` 补充 Homebrew Cask 与 Windows Winget 清单模板。

### English
- **Streaming PDF 1.5 Writer (`StreamingPdfWriter`)**: Streams page objects directly to a staging `.minraster.tmp` file and atomically promotes outputs via `sync_data` + `rename`, slashing peak RAM for 1,000+ page documents and preventing corrupted partial files.
- **Password-Protected PDF Support**: Added `CoreError::PasswordRequired`, `--password` flags on CLI (`compress` / `batch` / `verify`), and in-memory unlock prompts in the desktop queue (passwords are never persisted to disk).
- **Enhanced Outline Resolution**: `extract_toc_with_fallback` resolves `NamedDestination` outline items via `lopdf` `/Names -> /Dests` when PDFium returns unresolved page indices.
- **Batch Audit Reports & Packaging Templates**: Added `--report` / `--report-csv` CLI exports, desktop one-click CSV/JSON quality report export (`save_report_file`), and Homebrew/Winget templates under `docs/packaging/`.

---

## [0.3.0] - 2026-12-12

### 简体中文
- **有界生产者-消费者并发流水线**：通过有界 `sync_channel` 将 PDFium 单线程渲染与 Rayon 多核编码池重叠运行，消除渲染与编码彼此空等，显著提升多页吞吐并稳住内存上限。
- **双模式零膨胀防泄密水印 + 实时样式预览**：
  - 新增默认 **`Overlay` 轻量共享层**：整份 PDF 仅生成 1 份紧凑 `8-bit` 灰度 `/SMask` + `/ExtGState` 共享复用，无字体无文本且不干扰文档 MRC 黑白掩码抽提，多页体积增量几乎为零；
  - 保留 **`BurnIn` 像素硬烧录模式**（配合 MRC 白底防擦保护），支持 `Light / Medium / Strong`（淡/中/浓）与 `Sparse / Normal / Dense`（疏/中/密）调节，并在设置区提供本地 Canvas 实时水印样式预览。
- **桌面批量生产力与二进制 1:1 对比升级**：
  - 队列支持单行路线覆写（跟随全局 / 文档 MRC / PPT 感知）、单文件容错（「重试失败项」）、安全白名单「打开文档」（`open_output_file`）、自定义输出文件名后缀、保留子目录结构、实时剩余耗时 ETA 估算及整批输入/输出总计。
  - 新增二进制零 Base64 膨胀传输命令 `render_compare_pair_bin`，`SplitCompareModal` 采用 `Blob` URL 渲染并新增键盘快捷键（`←/→` 翻页、`+`/`-` 缩放、`Esc` 关闭）及目录书签章节快捷直达。

### English
- **Bounded Producer-Consumer Pipeline**: Overlaps PDFium page rendering and Rayon parallel encoding via a bounded `sync_channel`, reducing peak RAM usage and eliminating render/encode idle bubbles.
- **Dual-Mode Zero-Bloat Watermarks & Live Preview**:
  - Added `WatermarkMode::Overlay` (default): reuses one compact shared 8-bit grayscale `/SMask` + `/ExtGState` XObject across all pages with near-zero size overhead and zero MRC mask interference.
  - Kept `WatermarkMode::BurnIn` with MRC white-bleaching guard, configurable strength/density controls, and a live HTML5 Canvas `WatermarkPreview` card.
- **Desktop Batch Productivity & Binary 1:1 Inspection**:
  - Per-row route overrides, single-file fault isolation (`Retry Failed`), whitelisted `Open PDF` output launcher, custom filename suffix, nested folder tree preservation (`preserve_dir_tree`), live ETA estimation, and batch totals.
  - Binary IPC compare transport (`render_compare_pair_bin`) using `Blob` URLs, keyboard shortcuts (`ArrowLeft`/`ArrowRight`, `+`/`-`, `Esc`), and bookmark outline chapter quick-jump inside `SplitCompareModal`.

---

## [0.2.2] - 2026-12-12

### 简体中文
- **PDFium 进程级互斥与异步 IPC**：引入全局 `lock_pdfium()` 互斥锁并将 `inspect_pdfs` 与对比命令改为 `async fn` + `spawn_blocking`，防止导入与预览并发访问触发竞态或界面卡顿。
- **真实防复制核验回显**：`SplitCompareModal` 改为显示后端对实际压缩产物扫描测得的 `font_objects_count` 与 `extracted_text_chars`。
- **源文件类型识别与超大图纸防 OOM**：自动标识 `原版矢量` / `图片型` 文档（矢量文档转图增重时提示页均 `KB` 解释），并设置 `max_edge_px = 4800` 像素护栏防止 A0/A1 大图内存溢出。
- **配置持久化与安装包瘦身**：桌面端自动记忆参数设置并支持一键「恢复默认」；对 `.iconset` 图层做调色板优化将 `icon.icns` 缩减至 `125 KB`（macOS `.dmg` 回落至 `~5.9 MiB`）。
- **取消安全保护**：中止任务仅自动清理 `.tmp` 临时文件，绝不误删目标路径先前已有的完好旧文件。

### English
- **Process-Wide PDFium Mutex & Async Commands**: Added `lock_pdfium()` serialization and converted `inspect_pdfs` / compare commands to async `spawn_blocking`, preventing cross-thread PDFium races during concurrent imports and previews.
- **Real Anti-Copy Verification Badge**: `SplitCompareModal` now displays live structural verification counts (`font_objects_count`, `extracted_text_chars`) measured from the actual compressed PDF.
- **Source Origin Classification & Oversized Sheet Guard**: Added `is_vector_source` detection (`Vector` vs `Image PDF` tags with average KB/page tooltip explanations) and `max_edge_px = 4800` scaling guard to prevent OOM on giant A0/A1 drawings.
- **Settings Persistence & Installer Slimming**: Persisted desktop workbench preferences in `localStorage` with one-click `Reset Defaults`; quantized `.iconset` layers to shrink `icon.icns` to `~125 KB`.
- **Safe Cancellation**: Cancellation discards only staging `.tmp` files and never deletes previously valid output PDFs.

---

## [0.2.1] - 2026-12-12

### 简体中文
- **桌面端拖放导入与文件夹扫描**：接入 Tauri v2 `onDragDropEvent`，支持直接拖入 PDF 文件或整个目录并递归扫描导入。
- **中文抗锯齿防泄密水印**：引入 `ab_glyph` 跨平台加载系统 CJK 字体渲染 `-28°` 斜向防复制水印，彻底解决中文显示为方块问题。
- **1:1 像素对比与开源文档齐套**：修复对比页码 IPC 传参不匹配（`page_number` / `pageNumber`），新增页码跳转、`适应窗口 / 100% / 200%` 对齐缩放、鼠标拖拽拉帘、顶栏 GitHub 仓库入口及双语架构图/技术路线图。

### English
- **Desktop Drag & Drop Import**: Native Tauri v2 `onDragDropEvent` handling for `.pdf` files and folders with recursive backend scanning.
- **Anti-Aliased CJK & ASCII Watermarks**: `ab_glyph` cross-platform system font loader rendering `-28°` anti-aliased tiles.
- **1:1 Visual Inspection & Open-Source Assets**: Direct page jump, `Fit / 100% / 200%` aligned zoom, mouse-drag split slider, GitHub topbar link, dual-language architecture/route diagrams, `README.zh-CN.md`, and `CONTRIBUTING.md`.
- **Fixed**: Aligned `render_compare_pair` (`page_number` / `pageNumber`) IPC parameter mapping and fixed CJK watermark glyph fallback.

---

## [0.2.0] - 2026-12-12

### 简体中文
- 基于纯 Rust 内核（`pdfium-render` + `mozjpeg` + `ssimulacra2` + `quantette` + `fax` + `lopdf`）发布首个 Apache-2.0 开源版本，包含 `doc-mrc` / `ppt-adaptive` 双路线引擎、CLI 与 Tauri v2 桌面客户端。

### English
- Initial Pure Rust core (`pdfium-render` + `mozjpeg` + `ssimulacra2` + `quantette` + `fax` + `lopdf`), CLI, and Tauri v2 desktop app under Apache-2.0.
