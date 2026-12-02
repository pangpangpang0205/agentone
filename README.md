<div align="center">

# » Agentone

**The native macOS desktop workbench for running multiple AI coding agents side by side.**  
Built in pure **Rust + GPUI (Metal GPU)** — zero Electron, zero bloat, 60fps native performance.

`macOS 13+ (Apple Silicon & Intel)` · `Pure Rust + GPUI` · `Metal GPU 60fps` · `MIT License`

[**English**](README.md) · [**简体中文**](README.zh-CN.md)

<br />

<!-- Place your screenshot at docs/assets/hero.png -->
<img src="docs/assets/hero.png" alt="Agentone macOS Workbench" width="960" />

</div>

---

## Why Agentone?

If you run **Antigravity**, **Claude Code**, **Codex**, and **Gemini CLI** across multiple repositories, terminal tabs quickly turn into chaos: you lose track of which agent finished, which one is blocked waiting for approval, and which repo has uncommitted changes.

**Agentone** brings all your CLI coding agents into a single, ultra-fast macOS native cockpit — without touching your CLI configs or locking you into any vendor.

| Capability | Agentone | Electron Wrappers | Plain Terminal / tmux |
| :--- | :---: | :---: | :---: |
| **Rendering Engine** | Native Rust + GPUI (Metal) | Chromium + Node.js | Native / CPU |
| **Multi-Agent Matrix (2×2 / 3×2)** | Built-in live grid + auto-throttling | Heavy RAM per pane | Manual split |
| **Git Worktree Isolation** | 1-click toggle + auto-cleanup | Manual CLI | Manual CLI |
| **Smart Completion & Approval Alerts** | Soft audio + unread red dot | Basic or noisy | None |
| **Zero-Invasive CLI Telemetry** | Read-only live parsing (`5h/7d`, `t/s`) | Often injects hooks | None |
| **Native macOS CJK IME & Image Paste** | CoreText + `⌘V` PNG path paste | Web input lag | Partial |

---

## Key Features

### Multi-Agent Cockpit
- **5 Built-in Adapters**: First-class support for **Antigravity**, **Claude Code**, **Codex**, **Gemini CLI**, and standard **Terminal (`zsh`)**.
- **Matrix Mode (`⌘M`)**: Monitor and interact with 4 or 6 live agent terminals simultaneously (`2×2` / `3×2`), with automatic frame-rate throttling (60fps focused pane, 16fps background panes).
- **1-Click Git Worktree Isolation**: Launch parallel agents inside the same repository without file conflicts; worktrees are cleaned up automatically when the session closes.

### Real-Time Telemetry Without Account Risk
- **Unified Titlebar Capsule**: Live model & reasoning effort indicator, `5h` / `7d` usage rings, token throughput (`t/s`), and real-time host CPU sparkline + memory usage.
- **100% Read-Only & Zero-Invasive**: Agentone never modifies your `~/.claude`, `~/.gemini`, or CLI auth files and never calls undocumented remote endpoints — all metrics are parsed strictly locally and degrade gracefully to `--` when unavailable.

### Quiet, Attention-Respecting Notifications
- **No Noisy Banners**: Ordinary `Ready ↔ Running` flickers stay completely silent.
- **Only Notifies When It Matters**: Plays a gentle macOS native chime (`Tink` / `Purr`) and shows an unread red dot only when a real long-running task finishes or an agent pauses for human approval (`Enter to confirm`, `[y/N]`, etc.).

### Built for Speed on macOS
- **Native PTY + 24-bit TrueColor**: 10,000-line scrollback, 16ms frame coalescing, CoreText wide-character (CJK) rendering, macOS Chinese IME support, and `⌘V` clipboard image-to-temp-PNG pasting.
- **Live Git Files & Diff (`⌘O`)**: Real-time file watcher with Unified & Split Diff views.
- **Zero Main-Thread Blocking**: PTY I/O, Git status/diff (`gix`), SQLite persistence, and `sysinfo` hardware sampling all run on dedicated background threads.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `⌘N` | New agent session (with optional Git Worktree toggle) |
| `⌘W` | Close active session (with native macOS confirmation) |
| `⌘M` | Toggle Matrix multi-terminal view (`2×2` / `3×2`) |
| `⌘O` | Toggle live Git Files & Diff view |
| `⌘D` | Toggle System & Telemetry Dashboard |
| `⌘B` | Toggle left sidebar |
| `⌘↑` / `⌘↓` or `⌘[` / `⌘]` | Switch previous / next session |
| `⌘,` | Open About Agentone |
| `Esc` / `Enter` | Dismiss / confirm modal dialogs |

---

## Installation

### One-Line Install / Upgrade (Recommended)

Automatically detects Apple Silicon (`arm64`) or Intel (`x86_64`), downloads the latest GitHub Release, verifies SHA256, replaces `/Applications/Agentone.app`, and clears macOS Gatekeeper quarantine attributes (no manual `xattr -cr` needed):

```bash
curl -fsSL [https://raw.githubusercontent.com/pangpangpang0205/agentone/main/scripts/install.sh](https://raw.githubusercontent.com/pangpangpang0205/agentone/main/scripts/install.sh) | bash

### Requirements
- **macOS 13+** (Apple Silicon or Intel)
- **Rust toolchain** (1.85+ / Edition 2024)
- **Xcode Command Line Tools** (`xcode-select --install`)

### Build Standalone `Agentone.app`

```bash
git clone https://github.com/pangpangpang0205/agentone.git
cd agentone

# Build, bundle, and ad-hoc sign dist/Agentone.app
./scripts/bundle-macos.sh

# Launch the native macOS app
open dist/Agentone.app
```

### Run in Development Mode

```bash
cargo run -p agentone
```

### Run Verification Suite

```bash
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

---

## Architecture

```text
agentone/
├── crates/
│   ├── core/        # PTY manager (portable-pty + PGID cleanup), AgentRegistry,
│   │                # Git status/diff/worktree (gix + similar), SQLite store, read-only telemetry
│   ├── terminal/    # Custom Metal/CoreText terminal emulator (gpui-kit + alacritty_terminal),
│   │                # 16ms frame coalescing, CJK IME, clipboard PNG paste
│   └── app/         # GPUI desktop workbench: Sidebar, Titlebar capsule, Matrix, Diff, Dashboard, About
└── scripts/
    └── bundle-macos.sh  # One-step release build, AppIcon.icns generation, .app packaging & codesign
```

---

## Roadmap

- [x] Native GPUI + Metal multi-agent desktop shell
- [x] Custom 24-bit TrueColor PTY terminal with macOS CJK IME & image paste
- [x] 5 built-in Agent adapters + Git Worktree isolation
- [x] Matrix `2×2` / `3×2` live multi-terminal grid with dynamic frame throttling
- [x] Standalone `Agentone.app` bundler & native macOS modal interactions
- [ ] Homebrew Cask & GitHub Releases notarized `.dmg`
- [ ] Custom Agent adapter plugins via local TOML config
- [ ] Resizable sidebar & split-pane terminal layouts

---

## Contributing

Contributions, issues, and feature requests are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

---

## License

Licensed under the [MIT License](LICENSE).

<div align="center">
  <sub>If Agentone saves you from tab chaos, consider giving it a ⭐ on GitHub!</sub>
</div>
