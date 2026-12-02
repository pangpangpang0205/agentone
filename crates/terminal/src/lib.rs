//! GPUI 原生终端渲染组件（基于 gpui-kit 导出类型 + alacritty_terminal）。

pub mod clipboard;
pub mod element;
pub mod input;
pub mod state;

pub use input::{CopySelection, PasteClipboard, SendBackTab, SendTab, TerminalView};
pub use state::TerminalState;
