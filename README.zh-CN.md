<p align="center">
  <img src="docs/assets/logo.png" width="144" alt="minRasterPDF logo" />
</p>

<h1 align="center">minRasterPDF</h1>

<p align="center">
  <strong>跨平台纯 Rust PDF 光栅化与无字体防复制压缩工具</strong><br/>
  Tauri v2 桌面工作台 &bull; 单二进制 CLI &bull; 纯 Apache-2.0 开源协议
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>简体中文</strong>
</p>

---

`minRasterPDF` 可将 Word / PPT / WPS 导出的原版可编辑 PDF，以及其他软件生成的高体积图片版 PDF，统一转为清晰、轻量的防复制图片文档，同时保留完整的多级目录书签，在微信内置预览、浏览器与主流阅读器中都能正常打开。

## 为什么选择双路线纯 Rust 引擎？

传统的“导出图片型 PDF”工具往往采用统一低分辨率和有损 JPEG 压缩，导致长篇文档动辄膨胀到数百 MB，或者把小号正文、架构图细虚线和红章压得模糊不清。`minRasterPDF` 面向不同文档特征提供两条纯 Rust 处理路线：

| 方案对比 | 防复制校验 (`/Font = 0`) | 清晰度与红章保真 | 多级书签保留 | 典型体积表现 | 跨端运行依赖 |
| --- | --- | --- | --- | --- | --- |
| 常规“打印/导出图片 PDF” | 是 | 小字糊边 / 留白冗余大 | 常见丢失 | ~100–250+ MiB | 依赖系统打印驱动 |
| **`minRasterPDF`（`doc-mrc`）** | **实测 `0` 字体 / `0` 文本** | **250 DPI 无损掩码 + 155 DPI 护色背景** | **完整 UTF-16BE 目录树** | **均值 ~57 KB/页** | 纯 Rust + PDFium |
| **`minRasterPDF`（`ppt-adaptive`）** | **实测 `0` 字体 / `0` 文本** | **MozJPEG SSIM2 二分 vs `quantette` 调色板** | **完整 UTF-16BE 目录树** | **图文 PPT 最高减重 >80%** | 纯 Rust + PDFium |

## 项目系统架构

![minRasterPDF 项目系统架构图](docs/assets/architecture.zh-CN.png)

- **桌面端与 CLI 入口（`src/`、`src-tauri/`、`crates/cli/`）**：Tauri v2 + React 19 横向三模块工作台（PDF/文件夹拖放、设置自动持久化与一键恢复默认、单行路线覆写、密码解锁弹窗、实时 Canvas 水印预览、CSV/JSON 批量质检报告导出，以及支持真实 0 字体/0 文本校验、键盘快捷键与书签章节跳转的 **1:1 二进制拉帘对比**弹窗），配套单二进制跨平台 CLI。
- **并发编排与流式安全底座（`crates/core/`、`src-tauri/src/commands.rs`）**：进程级 PDFium 互斥锁 `lock_pdfium()` 与异步 IPC、有界生产者-消费者并发流水线、零拷贝流式 PDF 1.5 写入器 `StreamingPdfWriter`（同目录 `.minraster.tmp -> sync_data -> rename` 原子落盘，取消不删旧输出文件）、UTF-16BE 与 `NamedDestination` 目录解析、`max_edge_px` 超大图防 OOM 护栏与硬拦截 `UNSAFE_OUTPUT_PATH`。
- **双路线纯 Rust 核心引擎（`crates/core/`）**：整合 `pdfium-render`（开启批注与表单渲染保红章）、纯 Rust O(N) 形态学与 Voronoi 孔洞延拓（`morph.rs`）、`fax` CCITT4 / `flate2` 无损掩码、`mozjpeg` + 内存 `ssimulacra2` 感知搜索、`quantette` 调色板编码以及双模式 `ab_glyph` 中英文防泄密水印（默认全本共享单个透明 `/SMask` 图层几乎零体积增量，可选像素硬烧录）。

## 项目实现技术路线

![minRasterPDF 项目实现技术路线图](docs/assets/tech-route.zh-CN.png)

<details>
<summary>展开查看 Mermaid 文本流程图</summary>

```mermaid
flowchart LR
    A["导入原版/图片 PDF 或文件夹"] --> B["PDFium 光栅化（含批注与红章）"]
    B --> C{"是否启用水印?"}
    C -- "是" --> D["ab_glyph 加载系统 CJK/ASCII 字体 -28° 平铺"]
    D --> E
    C -- "否" --> E{"路线自动识别"}
    E -- "doc-mrc（文档方案）" --> F["250 DPI 掩码 (CCITT4/Flate) + 155 DPI 背景"]
    E -- "ppt-adaptive（PPT 演示）" --> G["MozJPEG (SSIM2) 与 quantette 调色板竞速"]
    F --> H["lopdf 零字体组装 + UTF-16BE 目录书签"]
    G --> H
    H --> I["输出 *_minraster.pdf + 1:1 像素质检"]
```

</details>

## 脱敏实测基准（`--preset balanced`，Apple Silicon）

| 文档类型 | 原版 PDF | 常规 200 DPI 图片版 | **minRasterPDF 压缩版** | 质检结果 |
| :--- | :---: | :---: | :---: | :--- |
| **长技术方案（593 页类文档）**<br>*纯 Rust `doc-mrc` 10 页样本实测均值 ~57 KB/页* | ~18 MiB | ~244 MiB | **~34–37 MiB** | `0` 字体、`0` 可提取文本、`qpdf --check` 通过；红章/骑缝章/细虚线锐利清晰 |
| **高清宣传 PPT（56 页整本全量实测）**<br>*纯 Rust `ppt-adaptive` 全量实测* | 91.97 MiB | 37.42 MiB | **17.89 MiB**（比原版小 **80.5%**） | `0` 字体、`0` 可提取文本、`qpdf --check` 通过；抽样 `SSIMULACRA2 = 77.15–77.67` |

## 快速上手

### 1. 桌面客户端（Tauri v2）

可直接安装 Release 发布包（macOS `.dmg` 安装包约 `5.9 MiB`，已内嵌 PDFium 运行库），或从源码构建：

```bash
./scripts/fetch-pdfium.sh        # 自动识别 mac-arm64 / mac-x64 / linux-x64 / linux-arm64 / win-x64
pnpm install
pnpm run dev:desktop             # 启动桌面端开发调试（支持 Vite HMR）
pnpm run build:release           # 生成各平台正式安装包（.dmg / .msi / .AppImage）
```

桌面端核心特性：
- 支持直接拖放或批量选择 Word / PPT / WPS 导出的原版 PDF、其他工具转出的大图 PDF，以及包含多个 PDF 的文件夹。
- 队列默认拆分为「源文件大小」「输出大小」「压缩比」独立数字列；悬停长文件名可查看完整文件名与绝对路径；每一行均支持一键打开源文件所在目录（`原目录`）。
- 支持中文、英文及数字混排斜向防泄密水印；支持对产物进行 `适应窗口 / 100% / 200%` 1:1 像素级拉帘对比与 `0 字体 / 0 文本流` 核验。

### 2. 命令行工具（`minrasterpdf` CLI）

```bash
# 编译 Release CLI 并自检环境
cargo build --release -p minrasterpdf-cli
./target/release/minrasterpdf doctor

# 自动识别路线压缩（横向 PPT / 纵向方案），默认保留多级书签
./target/release/minrasterpdf compress input.pdf -o output_minraster.pdf

# 指定档位（screen / balanced / print）与中英文斜向水印
./target/release/minrasterpdf compress input.pdf -o output.pdf --preset screen --watermark "内部资料 禁止复制"

# 递归批量处理整个目录
./target/release/minrasterpdf batch ./raw_pdfs -o ./protected_pdfs --preset balanced

# 一键核验防复制属性（0 字体/0 文本）、书签数与 SSIMULACRA2 画质分
./target/release/minrasterpdf verify input.pdf output_minraster.pdf
```

### CLI 子命令速查

| 子命令 | 用途 | 常用参数 |
| --- | --- | --- |
| `compress` | 压缩单个 PDF（MRC 或自适应路线） | `--mode`、`--preset`、`--mask-codec`、`--watermark`、`--watermark-mode`、`--watermark-strength`、`--watermark-density`、`--password`、`--pages`、`--save-raster`、`--drop-bookmarks`、`--json` |
| `rasterize` | 导出常规固定 DPI JPEG 图片型 PDF | `--dpi`、`--quality`、`--watermark`、`--drop-bookmarks` |
| `batch` | 递归批量压缩目录内全部 PDF | `--output-dir`、`--mode`、`--preset`、`--mask-codec`、`--workers`、`--watermark`、`--watermark-mode`、`--watermark-strength`、`--watermark-density`、`--password`、`--report` |
| `verify` | 检验 0 字体、0 文本、书签与 SSIMULACRA2 | `--pages`、`--dpi`、`--password`、`--report-csv`、`--json` |
| `doctor` | 检查 PDFium 动态库、`jbig2` 与并发线程数 | — |

## 给 AI Agent 使用（跨平台免客户端直跑）

在 Windows、Linux、WSL 或尚未发布桌面客户端的平台上，无需安装或编译 Tauri 桌面端（也无需 Node.js / pnpm / WebView），只需 `Rust` + 单二进制 CLI，即可让任意 AI Coding Agent（Claude Code、Codex、Cursor、Antigravity 等）直接克隆仓库或安装技能包并全自动处理 PDF。

仓库已内置标准 Agent 契约与可复用技能文件：
- 仓库级操作说明：[AGENTS.md](AGENTS.md)
- 标准 Agent Skill：[skills/minrasterpdf/SKILL.md](skills/minrasterpdf/SKILL.md)

### 方式一：给 AI Agent 发送的一键提示词

将以下提示词直接发给您的 AI 助手即可（把路径和水印换成您的实际需求）：

```text
请先克隆 https://github.com/cikorsky/minRasterPDF.git，并按仓库内的 AGENTS.md 与 skills/minrasterpdf/SKILL.md 初始化无客户端 CLI（macOS/Linux 用 ./scripts/fetch-pdfium.sh，Windows PowerShell 用 .\scripts\fetch-pdfium.ps1）。完成后帮我处理 <输入PDF或文件夹路径>：使用 balanced 档位转为防复制图片 PDF，叠加“内部资料 禁止复制”水印（--watermark-mode overlay），保留全部目录书签并输出到 *_minraster.pdf，最后运行 verify --json 确认 0 字体、0 文本并汇报压缩前后体积对比与 SSIMULACRA2 分数。
```

### 方式二：三端最小化 CLI 环境拉起（Agent / 终端通用）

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

### 面向 Agent 的确定性接口与退出码

- **结构化输出**：`compress` 与 `verify` 均支持 `--json` 机器可读输出；`batch` 支持 `--report report.json` 或 `report.csv` 汇总整批文件指标。
- **固定退出码（`verify`）**：`0` 表示防复制门禁通过（`font_objects_count == 0` 且 `extracted_text_chars == 0`）；`1` 表示输入路径、密码或 I/O 异常；`2` 表示仍残留字体或可提取文本。
- **默认省体积水印**：建议默认传入 `--watermark-mode overlay`（全本共用 1 份 `/SMask` 图层），避免多页纯文档水印膨胀。

## 常见问题（Troubleshooting）

1. **为什么有些纯文字的原版矢量 PDF 转换后文件反而比原文件更大？** 纯文字矢量 PDF 仅保存紧凑的排版与字形指令（常为 15–30 KB/页），光栅化为 250 DPI 防复制图片后约为 60–80 KB/页，属于正常的物理体积边界；而若是其他软件导出的一两百 MB 图片型 PDF 或图文密集的高清 PPT，`minRasterPDF` 通常可缩减 70%–85%。
2. **源码运行时提示缺少 PDFium 组件？** 运行 `./scripts/fetch-pdfium.sh` 下载对应平台库至 `src-tauri/resources/libs/`，或通过 `PDFIUM_LIB_PATH` 环境变量显式指定动态库路径。
3. **会覆盖我原有的 PDF 文件吗？** 不会。CLI 与桌面端均会强制附加 `_minraster.pdf` 后缀，且 Rust 后端对规范化输出路径做防覆盖硬拦截（撞名源文件时报错 `UNSAFE_OUTPUT_PATH`）。

## 隐私与开源许可声明

- **100% 本地离线处理**：所有文档光栅化、水印叠加、压缩与画质比对均在用户本机执行，绝不上传任何文档数据。
- **纯净商业友好协议（Apache-2.0）**：本项目依据 [Apache License 2.0](LICENSE) 开源，核心依赖全数兼容商用（`pdfium-render` MIT/Apache-2.0、`lopdf` MIT、`mozjpeg` IJG、`ssimulacra2` BSD-2-Clause、`quantette` MIT/Apache-2.0、`fax` MIT、`ab_glyph` Apache-2.0），不含 AGPL/GPL 传染依赖。

## 开发、分发与贡献

请参阅 [CONTRIBUTING.md](CONTRIBUTING.md)、[CHANGELOG.md](CHANGELOG.md) 以及 `docs/packaging/` 下的 Homebrew Cask / Winget 分发模板。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
pnpm run typecheck && pnpm run test:web && pnpm run build
```
