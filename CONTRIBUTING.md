# Contributing to Agentone

Thank you for your interest in contributing to **Agentone**!

## Development Setup

- **OS**: macOS 13+ (Metal GPU & CoreText native APIs)
- **Toolchain**: Rust 1.85+ (Edition 2024) + Xcode Command Line Tools

```bash
cargo run -p agentone
```

## Engineering Guidelines

1. **Zero Main-Thread Blocking**: All PTY I/O, Git operations (`gix`), SQLite queries, and system telemetry (`sysinfo`) must stay on background threads.
2. **Zero-Invasive CLI Policy**: Never silently modify external CLI global configs or auth files (`~/.claude`, `~/.gemini`, etc.). Telemetry must remain strictly read-only and degrade gracefully to `--`.
3. **macOS Native Feel**: Prefer clean GPUI + Metal rendering, native keyboard shortcuts, and non-intrusive notifications.

## Pre-PR Verification

Before opening a Pull Request, please run:

```bash
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

To verify the standalone macOS `.app` bundle:

```bash
./scripts/bundle-macos.sh
open dist/Agentone.app
```
