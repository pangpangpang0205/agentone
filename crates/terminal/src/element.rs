use crate::input::TerminalView;
use crate::state::{DEFAULT_BG_HEX, GridSnapshot, TerminalState};
use gpui_kit::*;
use std::sync::{Arc, Mutex};

/// 缓存渲染后的单元格尺寸与光标屏幕坐标（供鼠标选区与 macOS IME 候选框定位使用）。
#[derive(Debug, Clone, Copy)]
pub struct TerminalLayoutMetrics {
    pub origin: Point<Pixels>,
    pub cell_width: Pixels,
    pub line_height: Pixels,
    pub cursor_bounds: Bounds<Pixels>,
}

impl Default for TerminalLayoutMetrics {
    fn default() -> Self {
        Self {
            origin: point(px(0.), px(0.)),
            cell_width: px(8.0),
            line_height: px(20.0),
            cursor_bounds: Bounds::new(point(px(0.), px(0.)), size(px(8.0), px(20.0))),
        }
    }
}

pub struct TerminalElement {
    view: Entity<TerminalView>,
    focus_handle: FocusHandle,
    state: Arc<TerminalState>,
    metrics: Arc<Mutex<TerminalLayoutMetrics>>,
    marked_text: String,
    focused: bool,
    font_size: Pixels,
}

impl TerminalElement {
    pub fn new(
        view: Entity<TerminalView>,
        focus_handle: FocusHandle,
        state: Arc<TerminalState>,
        metrics: Arc<Mutex<TerminalLayoutMetrics>>,
        marked_text: String,
        focused: bool,
    ) -> Self {
        Self {
            view,
            focus_handle,
            state,
            metrics,
            marked_text,
            focused,
            font_size: px(13.0),
        }
    }
}

pub struct TerminalPrepaintState {
    snapshot: GridSnapshot,
    cell_width: Pixels,
    line_height: Pixels,
    base_font: Font,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = TerminalPrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let base_font = Font {
            family: "Menlo".into(),
            features: FontFeatures::default(),
            fallbacks: Some(FontFallbacks::from_fonts(vec![
                "JetBrains Mono".to_string(),
                "SF Mono".to_string(),
                "PingFang SC".to_string(),
            ])),
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
        };

        let probe_run = TextRun {
            len: 1,
            font: base_font.clone(),
            color: rgb(0xe6eaf2).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped_m =
            window
                .text_system()
                .shape_line("M".into(), self.font_size, &[probe_run], None);
        let cw: f32 = shaped_m.width.into();
        let cell_width = px(cw.max(7.2));
        let line_height = px(f32::from(self.font_size) * 1.48);

        let pad_x = 12.0f32;
        let pad_y = 8.0f32;
        let avail_w = (f32::from(bounds.size.width) - pad_x * 2.0).max(80.0);
        let avail_h = (f32::from(bounds.size.height) - pad_y * 2.0).max(40.0);
        let cols = (avail_w / f32::from(cell_width)).floor().max(20.0) as usize;
        let rows = (avail_h / f32::from(line_height)).floor().max(4.0) as usize;

        self.state.resize(cols, rows);
        let snapshot = self.state.snapshot_grid();

        let origin = point(bounds.origin.x + px(pad_x), bounds.origin.y + px(pad_y));
        let cursor_x = origin.x + cell_width * snapshot.cursor_col as f32;
        let cursor_y = origin.y + line_height * snapshot.cursor_row as f32;
        let cursor_bounds = Bounds::new(point(cursor_x, cursor_y), size(cell_width, line_height));

        if let Ok(mut m) = self.metrics.lock() {
            m.origin = origin;
            m.cell_width = cell_width;
            m.line_height = line_height;
            m.cursor_bounds = cursor_bounds;
        }

        TerminalPrepaintState {
            snapshot,
            cell_width,
            line_height,
            base_font,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // 必须在 Element::paint 阶段注册 macOS IME 输入处理器（否则 debug_assert_paint 会触发崩溃）
        if self.focused {
            window.handle_input(
                &self.focus_handle,
                ElementInputHandler::new(bounds, self.view.clone()),
                cx,
            );
        }

        // 1. 填充终端底色
        window.paint_quad(fill(bounds, rgb(DEFAULT_BG_HEX)));

        let pad_x = px(12.0);
        let pad_y = px(8.0);
        let origin_x = bounds.origin.x + pad_x;
        let origin_y = bounds.origin.y + pad_y;
        let cw = prepaint.cell_width;
        let lh = prepaint.line_height;

        // 2. 按行合批绘制背景矩形 + 连续相同样式文本 Run
        for (row_idx, row_cells) in prepaint.snapshot.lines.iter().enumerate() {
            let y = origin_y + lh * row_idx as f32;

            // 2a. 合并连续同背景色单元格
            let mut bg_run: Option<(usize, usize, Hsla)> = None;
            for cell in row_cells {
                let span = if cell.wide { 2 } else { 1 };
                match (bg_run, cell.bg) {
                    (Some((start, end, col)), Some(c)) if col == c && cell.col == end => {
                        bg_run = Some((start, end + span, col));
                    }
                    (Some((start, end, col)), next_bg) => {
                        let rect = Bounds::new(
                            point(origin_x + cw * start as f32, y),
                            size(cw * (end - start) as f32, lh),
                        );
                        window.paint_quad(fill(rect, col));
                        bg_run = next_bg.map(|c| (cell.col, cell.col + span, c));
                    }
                    (None, Some(c)) => {
                        bg_run = Some((cell.col, cell.col + span, c));
                    }
                    (None, None) => {}
                }
            }
            if let Some((start, end, col)) = bg_run {
                let rect = Bounds::new(
                    point(origin_x + cw * start as f32, y),
                    size(cw * (end - start) as f32, lh),
                );
                window.paint_quad(fill(rect, col));
            }

            // 2b. 合并连续相同样式文本 Run（跳过 WIDE_CHAR_SPACER）
            let mut text_buf = String::with_capacity(row_cells.len());
            let mut runs: Vec<TextRun> = Vec::new();
            let mut run_start_col: Option<usize> = None;
            let mut cur_style: Option<(Hsla, bool, bool, bool)> = None;
            let mut cur_len = 0usize;

            let flush_run = |text_buf: &mut String,
                             runs: &mut Vec<TextRun>,
                             run_start_col: &mut Option<usize>,
                             cur_style: &mut Option<(Hsla, bool, bool, bool)>,
                             cur_len: &mut usize,
                             window: &mut Window,
                             cx: &mut App| {
                if let Some((fg, bold, italic, underline)) = cur_style.take()
                    && *cur_len > 0
                {
                    let mut font = prepaint.base_font.clone();
                    if bold {
                        font.weight = FontWeight::BOLD;
                    }
                    if italic {
                        font.style = FontStyle::Italic;
                    }
                    runs.push(TextRun {
                        len: *cur_len,
                        font,
                        color: fg,
                        background_color: None,
                        underline: underline.then_some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(fg),
                            wavy: false,
                        }),
                        strikethrough: None,
                    });
                    *cur_len = 0;
                }
                if !text_buf.is_empty()
                    && let Some(start_col) = run_start_col.take()
                {
                    let shaped = window.text_system().shape_line(
                        SharedString::from(std::mem::take(text_buf)),
                        self.font_size,
                        runs,
                        None,
                    );
                    let _ = shaped.paint(
                        point(origin_x + cw * start_col as f32, y),
                        lh,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                    runs.clear();
                }
            };

            let mut expected_col = 0usize;
            for cell in row_cells {
                if cell.wide_spacer {
                    continue;
                }
                if cell.ch == ' ' && !cell.underline {
                    if !text_buf.is_empty() {
                        flush_run(
                            &mut text_buf,
                            &mut runs,
                            &mut run_start_col,
                            &mut cur_style,
                            &mut cur_len,
                            window,
                            cx,
                        );
                    }
                    expected_col = cell.col + 1;
                    continue;
                }
                // 宽字符（CJK / 全角符号）或非 ASCII 字符会走 fallback 字体（如 PingFang SC），
                // 其字形 advance width 与等宽网格（1x/2x cell_width）不一致；按单元格单独定位绘制，
                // 避免累计横向偏移导致光标向右漂移。
                if cell.wide || !cell.ch.is_ascii() {
                    if !text_buf.is_empty() {
                        flush_run(
                            &mut text_buf,
                            &mut runs,
                            &mut run_start_col,
                            &mut cur_style,
                            &mut cur_len,
                            window,
                            cx,
                        );
                    }
                    let mut font = prepaint.base_font.clone();
                    if cell.bold {
                        font.weight = FontWeight::BOLD;
                    }
                    if cell.italic {
                        font.style = FontStyle::Italic;
                    }
                    let ch_str = cell.ch.to_string();
                    let run = TextRun {
                        len: ch_str.len(),
                        font,
                        color: cell.fg,
                        background_color: None,
                        underline: cell.underline.then_some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(cell.fg),
                            wavy: false,
                        }),
                        strikethrough: None,
                    };
                    let shaped = window.text_system().shape_line(
                        SharedString::from(ch_str),
                        self.font_size,
                        &[run],
                        None,
                    );
                    let span_cols = if cell.wide { 2.0 } else { 1.0 };
                    let slot_w = f32::from(cw) * span_cols;
                    let dx = ((slot_w - f32::from(shaped.width)) * 0.5).max(0.0);
                    let _ = shaped.paint(
                        point(origin_x + cw * cell.col as f32 + px(dx), y),
                        lh,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                    expected_col = cell.col + if cell.wide { 2 } else { 1 };
                    continue;
                }
                if run_start_col.is_some() && cell.col != expected_col {
                    flush_run(
                        &mut text_buf,
                        &mut runs,
                        &mut run_start_col,
                        &mut cur_style,
                        &mut cur_len,
                        window,
                        cx,
                    );
                }
                if run_start_col.is_none() {
                    run_start_col = Some(cell.col);
                }
                let style_key = (cell.fg, cell.bold, cell.italic, cell.underline);
                if cur_style != Some(style_key) {
                    if let Some((fg, bold, italic, underline)) = cur_style.take()
                        && cur_len > 0
                    {
                        let mut font = prepaint.base_font.clone();
                        if bold {
                            font.weight = FontWeight::BOLD;
                        }
                        if italic {
                            font.style = FontStyle::Italic;
                        }
                        runs.push(TextRun {
                            len: cur_len,
                            font,
                            color: fg,
                            background_color: None,
                            underline: underline.then_some(UnderlineStyle {
                                thickness: px(1.),
                                color: Some(fg),
                                wavy: false,
                            }),
                            strikethrough: None,
                        });
                        cur_len = 0;
                    }
                    cur_style = Some(style_key);
                }
                let ch_len = cell.ch.len_utf8();
                text_buf.push(cell.ch);
                cur_len += ch_len;
                expected_col = cell.col + if cell.wide { 2 } else { 1 };
            }

            if !text_buf.is_empty() {
                flush_run(
                    &mut text_buf,
                    &mut runs,
                    &mut run_start_col,
                    &mut cur_style,
                    &mut cur_len,
                    window,
                    cx,
                );
            }
        }

        // 3. 绘制光标与 macOS IME 预编辑（marked text）
        if prepaint.snapshot.cursor_visible {
            let cx_pos = origin_x + cw * prepaint.snapshot.cursor_col as f32;
            let cy_pos = origin_y + lh * prepaint.snapshot.cursor_row as f32;

            if !self.marked_text.is_empty() {
                let mut font = prepaint.base_font.clone();
                font.weight = FontWeight::MEDIUM;
                let run = TextRun {
                    len: self.marked_text.len(),
                    font,
                    color: rgb(0xffffff).into(),
                    background_color: Some(rgb(0x252c40).into()),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.5),
                        color: Some(rgb(0x58a6ff).into()),
                        wavy: false,
                    }),
                    strikethrough: None,
                };
                let shaped = window.text_system().shape_line(
                    SharedString::from(self.marked_text.clone()),
                    self.font_size,
                    &[run],
                    None,
                );
                let _ = shaped.paint(
                    point(cx_pos, cy_pos),
                    lh,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            } else {
                let cursor_color: Hsla = if self.focused {
                    let mut c: Hsla = rgb(0x58a6ff).into();
                    c.a = 0.85;
                    c
                } else {
                    let mut c: Hsla = rgb(0x8b94a8).into();
                    c.a = 0.4;
                    c
                };
                let cursor_rect = Bounds::new(
                    point(cx_pos, cy_pos + px(1.)),
                    size(if self.focused { cw } else { px(2.) }, lh - px(2.)),
                );
                window.paint_quad(fill(cursor_rect, cursor_color));
            }
        }
    }
}
