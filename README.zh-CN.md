<div align="center">

# » Agentone

**专为 macOS 打造的纯 Rust + GPUI 原生多 Agent 桌面工作台。**  
零 Electron · Metal GPU 60fps 渲染 · 原生终端 · 一屏掌控所有 AI 编程助手。

`macOS 13+ (Apple Silicon / Intel)` · `纯 Rust + GPUI` · `Metal GPU 60fps` · `MIT License`

[**English**](README.md) · [**简体中文**](README.zh-CN.md)

<br />

<!-- 将你的实机截图放到 docs/assets/hero.png -->
<img src="docs/assets/hero.png" alt="Agentone macOS 工作台预览" width="960" />

</div>

---

## 为什么选择 Agentone？

当你同时在多个项目里并行运行 **Antigravity**、**Claude Code**、**Codex** 和 **Gemini CLI** 时，传统终端标签页很快就会失控：不知道哪个任务已经跑完、哪个卡在权限确认等人工审批、哪个仓库改乱了代码。

**Agentone** 用纯 Rust + GPUI（Metal 硬件加速）把多 Agent 终端、Git Worktree 隔离、实时 Diff 与轻量化遥测融进一个原生 macOS 桌面工作台——**零侵入外部 CLI 配置，启动即用**。

| 核心能力 | Agentone | Electron 套壳应用 | 普通终端 / tmux |
| :--- | :---: | :---: | :---: |
| **底层引擎** | 纯 Rust + GPUI（Metal GPU） | Chromium + Node.js | 原生 / CPU |
| **Matrix 多终端矩阵（2×2 / 3×2）** | 内置实时同屏 + 非聚焦自动降频 | 内存占用高 | 手动分屏 |
| **Git Worktree 并行隔离** | 一键开关 + 关闭会话自动清理 | 手动敲命令 | 手动敲命令 |
| **智能完成 / 人工介入提醒** | 柔和提示音 + 未读小红点 | 简陋或刷屏打扰 | 无 |
| **只读遥测状态栏** | 本地解析模型 / `5h·7d` / `t/s` | 常改写配置或挂钩 | 无 |
| **macOS 中文输入法与截图粘贴** | CoreText + `⌘V` 自动落盘 PNG | Web 延迟明显 | 部分支持 |

---

## 核心特性

### 一屏编排多 Agent
- **内置 5 大适配器**：开箱支持 **Antigravity**、**Claude Code**、**Codex**、**Gemini CLI** 与标准 **Terminal（zsh）**，默认尊重你本机 CLI 的模型与配置。
- **Matrix 多终端矩阵（`⌘M`）**：支持 `2×2` / `3×2` 同屏实时交互；聚焦终端保持 60fps 流畅刷新，非聚焦格自动降频省电。
- **一键 Git Worktree 隔离**：同一仓库并行开多个 Agent 互不踩踏代码，关闭会话时后台自动清理临时工作树。

### 零侵入实时遥测
- **一体化顶部遥测胶囊**：实时呈现当前模型与推理强度、`5h / 7d` 额度圆环、输出速率（`t/s`），以及宿主机 CPU Sparkline 折线与内存占用。
- **100% 本地只读，无封号风险**：绝不修改外部 CLI 全局配置或鉴权文件，不额外调用任何未公开接口；无数据时优雅降级为 `--`。

### 克制、不打扰的提醒机制
- **过滤普通状态抖动**：日常输入、启动横幅、状态栏刷新带来的 `Ready ↔ Running` 切换完全静音。
- **只在真正需要你时提醒**：仅当长任务真正执行完成，或终端停在权限确认 / 安全提示（`Enter to confirm`、`[y/N]` 等）需要人工介入时，播放柔和的 macOS 原生提示音（`Tink` / `Purr`）并在侧边栏点亮小红点。

### 极致 macOS 原生体验
- **自研 Metal / CoreText 终端**：支持 24-bit TrueColor、10,000 行回滚、16ms 帧合并、CJK 宽字符对齐、原生中文输入法（IME）以及 `⌘V` 剪贴板图片直接粘贴为临时 PNG 路径。
- **实时 Git Files & Diff（`⌘O`）**：后台监听文件变动，支持 Unified 与 Split 双视图对比。
- **零主线程阻塞**：PTY 读写、Git 状态/Diff（`gix`）、SQLite 持久化与 `sysinfo` 硬件采样全部在独立后台线程完成。

---

## 常用快捷键

| 快捷键 | 功能 |
| :--- | :--- |
| `⌘N` | 新建 Agent 会话（支持一键开启 Git Worktree 隔离） |
| `⌘W` | 关闭当前会话（Apple `NSAlert` 原生风格确认弹窗） |
| `⌘M` | 切换 Matrix 多终端矩阵（`2×2` / `3×2`） |
| `⌘O` | 切换实时 Git Files & Diff 视图 |
| `⌘D` | 切换 Dashboard 系统与遥测面板 |
| `⌘B` | 折叠 / 展开左侧边栏 |
| `⌘↑` / `⌘↓` 或 `⌘[` / `⌘]` | 切换上 / 下一个会话 |
| `⌘,` | 打开科技感 About Agentone 面板 |
| `Esc` / `Enter` | 取消 / 确认弹窗 |

---

## 安装与构建

### 一键安装 / 升级（推荐）

自动识别 Apple Silicon（`arm64`）或 Intel（`x86_64`），拉取最新 GitHub Release、校验 SHA256、覆盖安装到 `/Applications/Agentone.app` 并自动清理隔离属性（升级无需再手动执行 `xattr -cr`）：

```bash
curl -fsSL [https://raw.githubusercontent.com/pangpangpang0205/agentone/main/scripts/install.sh](https://raw.githubusercontent.com/pangpangpang0205/agentone/main/scripts/install.sh) | bash

### 环境要求
- **macOS 13+**（Apple Silicon / Intel）
- **Rust 工具链**（1.85+ / Edition 2024）
- **Xcode Command Line Tools**（`xcode-select --install`）

### 一键打包独立 `Agentone.app`

```bash
git clone https://github.com/pangpangpang0205/agentone.git
cd agentone

# 编译 Release、生成图标、组装并签名 dist/Agentone.app
./scripts/bundle-macos.sh

# 直接启动应用
open dist/Agentone.app
```

### 开发模式运行

```bash
cargo run -p agentone
```

### 代码检查与测试

```bash
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

---

## 项目架构

```text
agentone/
├── crates/
│   ├── core/        # PTY 管理器（portable-pty + PGID 进程树清理）、AgentRegistry、
│   │                # Git 状态/Diff/Worktree（gix + similar）、SQLite 持久化、只读遥测
│   ├── terminal/    # 自研 Metal/CoreText 终端引擎（gpui-kit + alacritty_terminal）、
│   │                # 16ms 帧合并、中文 IME、剪贴板图片粘贴
│   └── app/         # GPUI 桌面工作台：侧边栏、顶部遥测胶囊、Matrix、Diff、Dashboard、About
└── scripts/
    └── bundle-macos.sh  # 一键 Release 编译、AppIcon.icns 生成、.app 打包与签名
```

---

## 路线图

- [x] 纯 Rust + GPUI（Metal）多 Agent 桌面工作台
- [x] 自研 24-bit TrueColor PTY 终端（支持 macOS 中文 IME 与图片粘贴）
- [x] 5 大内置 Agent 适配器 + Git Worktree 隔离
- [x] Matrix `2×2` / `3×2` 实时多终端矩阵与动态降频
- [x] 独立 `Agentone.app` 打包脚本与原生风格弹窗交互
- [ ] Homebrew Cask 与 GitHub Releases 公证 `.dmg` 安装包
- [ ] 通过本地 TOML 自定义第三方 Agent 适配器
- [ ] 左侧边栏拖拽调宽与自由分屏布局

---

## 参与贡献

欢迎提交 Issue、PR 或分享你的多 Agent 工作流！详见 [CONTRIBUTING.md](CONTRIBUTING.md)。

---

## 开源协议

基于 [MIT License](LICENSE) 开源。

<div align="center">
  <sub>如果 Agentone 帮你告别了终端标签页地狱，欢迎点一个 ⭐ Star 支持！</sub>
</div>
