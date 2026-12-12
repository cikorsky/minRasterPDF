# Contributing to minRasterPDF

感谢对 `minRasterPDF` 的关注与贡献。无论提交 Bug 反馈、文档改进还是代码 Pull Request，均请遵循以下项目约定。

## 仓库结构

```text
minRasterPDF/
├── Cargo.toml                  # Rust Workspace 配置（v0.4.0，Apache-2.0）
├── package.json                # Tauri v2 + React 19 前端配置
├── crates/
│   ├── core/                   # 纯 Rust 压缩内核（PDFium 渲染、MRC、PPT 自适应、双模式水印、流式写入、防复制校验）
│   └── cli/                    # minrasterpdf 命令行工具（compress / rasterize / batch / verify / doctor）
├── src-tauri/                  # Tauri v2 桌面宿主（最小化权限白名单、批处理调度与二进制 1:1 对比 IPC）
├── src/                        # React 19 + TypeScript + Vite 横向分层工作台
├── scripts/
│   ├── fetch-pdfium.sh         # 自动获取 macOS/Linux/Git-Bash 平台 PDFium 动态库（不入库）
│   ├── fetch-pdfium.ps1        # Windows PowerShell 原生获取 pdfium.dll（支持 Agent 免客户端启动）
│   └── package-release.sh      # 统一打包带版本号的桌面端与 CLI 发布归档及 SHA256SUMS
├── skills/
│   └── minrasterpdf/SKILL.md   # 面向 Claude Code / Codex / Cursor / Antigravity 的标准 Agent 技能
├── docs/
│   ├── assets/                 # README 视觉资产（logo / architecture / tech-route，已压缩体积）
│   ├── packaging/              # Homebrew Cask 与 Windows Winget 分发清单模板
│   ├── ci.example.yml          # GitHub Actions 三端 CI 模板（需要时复制至 .github/workflows/ci.yml）
│   └── release.example.yml     # GitHub Actions 多端发版模板（所有 Release 资产自动携带版本号）
├── AGENTS.md                   # AI Agent 跨平台零 GUI CLI 操作指南与退出码契约
├── CHANGELOG.md
├── README.md                   # English README
└── README.zh-CN.md             # 简体中文文档
```

## 本地开发环境准备

```bash
# 1. 下载当前系统对应的 PDFium 动态库
./scripts/fetch-pdfium.sh

# 2. 安装前端依赖
pnpm install

# 3. 运行 Rust 与前端全部校验
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
pnpm run typecheck
pnpm run test:web
pnpm run build

# 4. 启动桌面端开发调试或打正式包
pnpm run dev:desktop
pnpm run build:release
```

## 提交规范与底线要求

1. **许可协议纯洁性**：严禁引入 GPL / AGPL 等传染性协议依赖（所有核心 crate 须兼容 `Apache-2.0` / `MIT` / `BSD` / `IJG`）。
2. **源文件安全保护**：所有输出逻辑须继续遵守不可覆盖源 PDF 的硬拦截契约（`UNSAFE_OUTPUT_PATH`）。
3. **禁止提交二进制与敏感文档**：禁止向仓库提交 `.pdf` 样例文档、商业字体 `.ttf`/`.ttc`/`.otf`、动态库 `.dylib`/`.dll`/`.so` 以及个人本地绝对路径。
4. **验证门禁**：提交 PR 前请在本地完整跑通 `cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --release` 以及 `pnpm run typecheck && pnpm run test:web`。
