# GPUI Kit 0.12.0 API 核验笔记

本文档记录 Phase 0 阶段从本地 `~/.cargo/registry/src` 中的 `gpui-kit-0.12.0`、`gpui-component-0.12.0` 与 `gpui-base-0.12.0` 源码直接核验的真实模块路径与 API 签名。编写任何 UI 代码前以此为准，严禁凭记忆编造旧版 API。

## 1. 依赖与版本映射（已通过 `cargo check --workspace` 验证）

- `gpui-kit = "0.12.0"`（Edition 2024，默认开启 `gpui-pre`、`component`、`assets`）
  - `gpui_kit::*` → re-export `gpui-pre = 0.3.15`（macOS 后端 `gpui-pre-macos 0.3.15` + `gpui-pre-apple 0.3.15`）
  - `gpui_kit::platform` → `gpui-pre-platform 0.3.15`
  - `gpui_kit::base` → `gpui-base 0.12.0`
  - `gpui_kit::component` → `gpui-component 0.12.0`
  - `gpui_kit::assets` → `gpui-kit-assets 0.12.0`

## 2. 应用启动与窗口初始化

```rust
use gpui_kit::{component::label::Label, *};

// 必须使用 gpui_kit::actions! 宏定义 Action（不直接依赖 gpui crate）
gpui_kit::actions!(workbench, [Quit]);

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            // 一次性初始化 gpui-component 与 gpui-base（含 theme、dock、diff、list、input 等）
            gpui_kit::init(cx);

            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("OneRust Workbench".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.), px(13.))),
                }),
                ..WindowOptions::default()
            };

            // open_window 自动将根视图包裹在 gpui_kit::base::Root 中
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| WorkbenchView::new(window, cx))
            })
            .expect("failed to open window");
            cx.activate(true);
        });
}
```

## 3. 核验可用的 `gpui_kit::component` 核心模块

| 用途 | 模块路径 | 说明 |
| :--- | :--- | :--- |
| 一体化顶栏 | `gpui_kit::component::TitleBar`（`title_bar`） | macOS 左侧自动预留红绿灯区（`TITLE_BAR_LEFT_PADDING = 80px`），支持 `.child(...)` 自定义内容 |
| 主题系统 | `gpui_kit::component::theme` / `ActiveTheme` | `gpui_kit::init(cx)` 自动初始化全局主题 |
| 可拖拽分栏 | `gpui_kit::component::resizable` | `h_resizable`, `v_resizable`, `resizable_panel`, `ResizableState` |
| 虚拟列表 | `gpui_kit::component::VirtualList` | `v_virtual_list`, `h_virtual_list`, `VirtualListScrollHandle` |
| 树形与侧边栏 | `gpui_kit::component::tree` / `sidebar` | 支持树形会话列表与侧边栏组件 |
| Diff 与高亮 | `gpui_kit::component::diff` / `highlighter` | 内置 Diff 与语法高亮基础能力（按需开启 `tree-sitter-*` feature） |
| 图表与绘图 | `gpui_kit::component::chart` / `plot` | 用于 Dashboard 遥测曲线与顶栏 Sparkline |
| 输入与交互 | `gpui_kit::component::{input, button, switch, dialog, popover, kbd, tooltip, notification}` | 完整桌面表单与弹层组件 |

## 4. `gix` 特性注意点

`gix = "0.91.0"` 若设置 `default-features = false`，**必须显式包含 `"sha1"` 与 `"basic"`**（否则 `gix-hash` 会报 `Please set either the sha1 or the sha256 feature flag`），当前锁定配置为：

```toml
gix = { version = "0.91.0", default-features = false, features = ["basic", "status", "sha1", "worktree-mutation"] }
```
