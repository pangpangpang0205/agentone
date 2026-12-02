use crate::clipboard;
use crate::element::{TerminalElement, TerminalLayoutMetrics, TerminalRenderCache};
use crate::state::{GridPos, SelectionRange, TerminalState};
use anyhow::Result;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use workbench_core::pty::PtyConfig;

gpui_kit::actions!(terminal, [CopySelection, PasteClipboard, SendTab, SendBackTab]);

/// 快捷键分层与 ANSI 序列无损编码。
/// 返回 `None` 表示交由上层应用或系统输入法（IME）处理。
pub fn encode_keystroke(ks: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    // 应用级 Cmd 快捷键不透传给 PTY
    if ks.modifiers.platform {
        return None;
    }

    let key = ks.key.as_str();

    // Ctrl + A..Z 无损透传（含 Ctrl+C / Ctrl+D / Ctrl+O / Ctrl+R）
    if ks.modifiers.control && !ks.modifiers.alt && key.len() == 1 {
        let ch = key.as_bytes()[0].to_ascii_lowercase();
        if ch.is_ascii_lowercase() {
            return Some(vec![ch - b'a' + 1]);
        }
        return match ch {
            b'[' => Some(vec![0x1b]),
            b'\\' => Some(vec![0x1c]),
            b']' => Some(vec![0x1d]),
            b'^' | b'6' => Some(vec![0x1e]),
            b'_' | b'-' => Some(vec![0x1f]),
            b' ' | b'2' => Some(vec![0x00]),
            _ => None,
        };
    }

    let seq: Option<&[u8]> = match key {
        "escape" => Some(b"\x1b"),
        "enter" => {
            if ks.modifiers.shift {
                Some(b"\x1b[13;2u")
            } else {
                Some(b"\r")
            }
        }
        "backspace" => Some(b"\x7f"),
        "tab" => {
            if ks.modifiers.shift {
                Some(b"\x1b[Z")
            } else {
                Some(b"\t")
            }
        }
        "up" => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        "down" => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        "right" => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        "left" => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        "home" => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        "end" => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        "pageup" => Some(b"\x1b[5~"),
        "pagedown" => Some(b"\x1b[6~"),
        "delete" => Some(b"\x1b[3~"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };

    if let Some(bytes) = seq {
        return Some(bytes.to_vec());
    }

    // Alt + 单字符转 ESC 前缀
    if ks.modifiers.alt
        && !ks.modifiers.control
        && let Some(ch) = ks.key_char.as_deref()
        && !ch.is_empty()
    {
        let mut out = Vec::with_capacity(ch.len() + 1);
        out.push(0x1b);
        out.extend_from_slice(ch.as_bytes());
        return Some(out);
    }

    None
}

/// 完整的 GPUI 原生终端视图（支持聚焦、滚屏、拖拽选区、⌘C/⌘V 图片粘贴、macOS 中文 IME 与动态帧率控制）。
pub struct TerminalView {
    state: Arc<TerminalState>,
    metrics: Arc<Mutex<TerminalLayoutMetrics>>,
    render_cache: Arc<Mutex<TerminalRenderCache>>,
    focus_handle: FocusHandle,
    frame_interval_ms: Arc<AtomicU64>,
    marked_text: String,
    dragging: bool,
    drag_activated: bool,
    drag_start: Option<GridPos>,
    drag_start_px: Option<Point<Pixels>>,
    last_scroll_at: Option<Instant>,
    scroll_pixel_accum: f32,
    copied_toast_visible: bool,
    copied_toast_seq: u64,
}

impl TerminalView {
    pub fn spawn(config: PtyConfig, cx: &mut Context<Self>) -> Result<Self> {
        let state = Arc::new(TerminalState::spawn(config)?);
        let dirty_rx = state.dirty_receiver();
        let frame_interval_ms = Arc::new(AtomicU64::new(16));
        let interval_bg = Arc::clone(&frame_interval_ms);

        // 事件驱动监听后台脏信号（空闲时零唤醒；收到输出后再按 frame_interval_ms 合并帧）
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while dirty_rx.recv_async().await.is_ok() {
                while dirty_rx.try_recv().is_ok() {}
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                let ms = interval_bg.load(Ordering::Relaxed).clamp(16, 250);
                cx.background_executor()
                    .timer(Duration::from_millis(ms))
                    .await;
            }
        })
        .detach();

        Ok(Self {
            state,
            metrics: Arc::new(Mutex::new(TerminalLayoutMetrics::default())),
            render_cache: Arc::new(Mutex::new(TerminalRenderCache::default())),
            focus_handle: cx.focus_handle(),
            frame_interval_ms,
            marked_text: String::new(),
            dragging: false,
            drag_activated: false,
            drag_start: None,
            drag_start_px: None,
            last_scroll_at: None,
            scroll_pixel_accum: 0.0,
            copied_toast_visible: false,
            copied_toast_seq: 0,
        })
    }

    pub fn set_frame_interval_ms(&self, ms: u64) {
        self.frame_interval_ms
            .store(ms.clamp(16, 250), Ordering::Relaxed);
    }

    pub fn terminal_state(&self) -> Arc<TerminalState> {
        Arc::clone(&self.state)
    }

    pub fn shutdown(&self) {
        self.state.shutdown();
    }

    fn point_to_grid(&self, pt: Point<Pixels>) -> GridPos {
        let m = *self.metrics.lock().unwrap();
        let dx = (f32::from(pt.x) - f32::from(m.origin.x)).max(0.0);
        let dy = (f32::from(pt.y) - f32::from(m.origin.y)).max(0.0);
        let col = (dx / f32::from(m.cell_width).max(1.0)).floor() as usize;
        let row = (dy / f32::from(m.line_height).max(1.0)).floor() as usize;
        GridPos { row, col }
    }

    /// 将当前终端选区复制到 macOS 系统剪贴板（双通道：GPUI 原生 NSPasteboard + arboard 兜底），并短暂显示「已复制」轻提示。
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.state.selected_text();
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        let _ = clipboard::copy_text(&text);
        self.copied_toast_seq = self.copied_toast_seq.wrapping_add(1);
        let seq = self.copied_toast_seq;
        self.copied_toast_visible = true;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(Duration::from_millis(850))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.copied_toast_seq == seq {
                    view.copied_toast_visible = false;
                    cx.notify();
                }
            });
        })
        .detach();
        true
    }

    /// 从 macOS 系统剪贴板粘贴文本或图片（PNG 落盘路径）到当前终端。
    pub fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Ok(Some(bytes)) = clipboard::read_paste_bytes(self.state.is_bracketed_paste()) {
            self.state.set_selection(None);
            self.state.write_bytes(&bytes);
            cx.notify();
            return;
        }
        if let Some(item) = cx.read_from_clipboard()
            && let Some(text) = item.text()
            && !text.is_empty()
        {
            self.state.set_selection(None);
            if self.state.is_bracketed_paste() {
                let mut out = Vec::with_capacity(text.len() + 12);
                out.extend_from_slice(b"\x1b[200~");
                out.extend_from_slice(text.as_bytes());
                out.extend_from_slice(b"\x1b[201~");
                self.state.write_bytes(&out);
            } else {
                self.state.write_bytes(text.as_bytes());
            }
            cx.notify();
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;

        // ⌘C 复制选中文本
        if ks.modifiers.platform && ks.key.eq_ignore_ascii_case("c") {
            if self.copy_selection(cx) {
                cx.stop_propagation();
            }
            return;
        }

        // ⌘V 粘贴文本或剪贴板图片（PNG 落盘路径）
        if ks.modifiers.platform && ks.key.eq_ignore_ascii_case("v") {
            self.paste_clipboard(cx);
            cx.stop_propagation();
            return;
        }

        // 若正在进行中文 IME 组字，交由 EntityInputHandler 处理，不拦截普通字符
        if !self.marked_text.is_empty() {
            return;
        }

        if let Some(bytes) = encode_keystroke(ks, self.state.is_app_cursor()) {
            self.state.set_selection(None);
            self.state.write_bytes(&bytes);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// macOS 中文输入法（IME）支持：精准上报终端光标屏幕坐标，防止候选框漂移与吞字。
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.marked_text.clone())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self.marked_text.encode_utf16().count();
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if self.marked_text.is_empty() {
            None
        } else {
            Some(0..self.marked_text.encode_utf16().count())
        }
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.marked_text.is_empty() {
            self.marked_text.clear();
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text.clear();
        if !text.is_empty() {
            self.state.set_selection(None);
            self.state.write_bytes(text.as_bytes());
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text = new_text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let m = *self.metrics.lock().ok()?;
        Some(m.cursor_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(0)
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);

        let show_copied = self.copied_toast_visible;

        div()
            .id("terminal-viewport")
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .key_context("Terminal")
            .on_action(cx.listener(|this, _: &CopySelection, _, cx| {
                this.copy_selection(cx);
            }))
            .on_action(cx.listener(|this, _: &PasteClipboard, _, cx| {
                this.paste_clipboard(cx);
            }))
            .on_action(cx.listener(|this, _: &SendTab, _, cx| {
                if this.marked_text.is_empty() {
                    this.state.set_selection(None);
                    this.state.write_bytes(b"\t");
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &SendBackTab, _, cx| {
                if this.marked_text.is_empty() {
                    this.state.set_selection(None);
                    this.state.write_bytes(b"\x1b[Z");
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                // 触摸板/滚轮滑动时立即终止任何拖拽状态，彻底避免滚动误触发文字选择
                this.dragging = false;
                this.drag_activated = false;
                this.drag_start = None;
                this.drag_start_px = None;
                this.last_scroll_at = Some(Instant::now());

                let delta_y = match event.delta {
                    ScrollDelta::Lines(pt) => {
                        this.scroll_pixel_accum = 0.0;
                        pt.y.round() as i32
                    }
                    ScrollDelta::Pixels(pt) => {
                        this.scroll_pixel_accum += f32::from(pt.y);
                        let step = 18.0_f32;
                        let lines = (this.scroll_pixel_accum / step).trunc() as i32;
                        if lines != 0 {
                            this.scroll_pixel_accum -= lines as f32 * step;
                        }
                        lines
                    }
                };
                if delta_y != 0 {
                    this.state.scroll_lines(delta_y);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    let pos = this.point_to_grid(event.position);
                    if event.click_count >= 3 {
                        this.dragging = false;
                        this.drag_activated = false;
                        this.drag_start = None;
                        this.drag_start_px = None;
                        this.state.set_selection(this.state.line_selection(pos.row));
                        // 类 tmux：三击选整行立即自动复制
                        this.copy_selection(cx);
                    } else if event.click_count == 2 {
                        this.dragging = false;
                        this.drag_activated = false;
                        this.drag_start = None;
                        this.drag_start_px = None;
                        this.state.set_selection(this.state.word_selection(pos));
                        // 类 tmux：双击选词立即自动复制
                        this.copy_selection(cx);
                    } else {
                        let just_scrolled = this
                            .last_scroll_at
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(120));
                        this.dragging = !just_scrolled;
                        this.drag_activated = false;
                        this.drag_start = if just_scrolled { None } else { Some(pos) };
                        this.drag_start_px = if just_scrolled {
                            None
                        } else {
                            Some(event.position)
                        };
                        this.state.set_selection(None);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    // 右键快捷复制当前选中文本
                    if this.copy_selection(cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                if !this.dragging {
                    return;
                }
                // 严格校验左键确实处于按下状态，防止触摸板手势/弹窗切换后拖拽状态粘滞
                if event.pressed_button != Some(MouseButton::Left) {
                    this.dragging = false;
                    this.drag_activated = false;
                    this.drag_start = None;
                    this.drag_start_px = None;
                    return;
                }
                let Some(start) = this.drag_start else {
                    return;
                };
                if !this.drag_activated {
                    if let Some(start_px) = this.drag_start_px {
                        let dx = f32::from(event.position.x) - f32::from(start_px.x);
                        let dy = f32::from(event.position.y) - f32::from(start_px.y);
                        if dx.hypot(dy) < 4.0 {
                            return;
                        }
                    }
                    this.drag_activated = true;
                }
                let end = this.point_to_grid(event.position);
                if start != end {
                    this.state
                        .set_selection(Some(SelectionRange { start, end }));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    let should_copy = this.dragging && this.drag_activated;
                    this.dragging = false;
                    this.drag_activated = false;
                    this.drag_start = None;
                    this.drag_start_px = None;
                    if should_copy {
                        // 类 tmux：鼠标松开即自动复制选中内容
                        this.copy_selection(cx);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    let should_copy = this.dragging && this.drag_activated;
                    this.dragging = false;
                    this.drag_activated = false;
                    this.drag_start = None;
                    this.drag_start_px = None;
                    if should_copy {
                        this.copy_selection(cx);
                    }
                }),
            )
            .child(TerminalElement::new(
                cx.entity(),
                self.focus_handle.clone(),
                Arc::clone(&self.state),
                Arc::clone(&self.metrics),
                Arc::clone(&self.render_cache),
                self.marked_text.clone(),
                focused,
            ))
            .when(show_copied, |el| {
                let mut bg: Hsla = rgb(0x1d2334).into();
                bg.a = 0.92;
                let mut border: Hsla = rgb(0x58a6ff).into();
                border.a = 0.45;
                el.child(
                    div()
                        .absolute()
                        .top(px(10.))
                        .right(px(12.))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .shadow_md()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0xe6eaf2))
                        .child(div().text_color(rgb(0x3fb950)).child("✓"))
                        .child("已复制"),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn encodes_ctrl_c_esc_and_arrows_losslessly() {
        let ctrl_c = Keystroke::parse("ctrl-c").unwrap();
        assert_eq!(encode_keystroke(&ctrl_c, false), Some(vec![0x03]));

        let ctrl_o = Keystroke::parse("ctrl-o").unwrap();
        assert_eq!(encode_keystroke(&ctrl_o, false), Some(vec![0x0f]));

        let esc = Keystroke::parse("escape").unwrap();
        assert_eq!(encode_keystroke(&esc, false), Some(b"\x1b".to_vec()));

        let up = Keystroke::parse("up").unwrap();
        assert_eq!(encode_keystroke(&up, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(encode_keystroke(&up, true), Some(b"\x1bOA".to_vec()));

        let tab = Keystroke::parse("tab").unwrap();
        assert_eq!(encode_keystroke(&tab, false), Some(b"\t".to_vec()));

        let shift_tab = Keystroke::parse("shift-tab").unwrap();
        assert_eq!(encode_keystroke(&shift_tab, false), Some(b"\x1b[Z".to_vec()));

        // 应用级 Cmd 快捷键不透传
        let cmd_o = Keystroke::parse("cmd-o").unwrap();
        assert_eq!(encode_keystroke(&cmd_o, false), None);
    }
}
