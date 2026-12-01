use alacritty_terminal::event::{Event as AlacEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{self, Color, NamedColor};
use anyhow::Result;
use flume::{Receiver, Sender};
use gpui_kit::{Hsla, Rgba, rgb};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use workbench_core::pty::{PtyConfig, PtyHandle};

pub const DEFAULT_BG_HEX: u32 = 0x12141c;
pub const DEFAULT_FG_HEX: u32 = 0xe6eaf2;

#[derive(Debug, Clone, Copy)]
pub struct TermSize {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Clone)]
pub struct EventProxy {
    pty_write_tx: Sender<Vec<u8>>,
    dirty_tx: Sender<()>,
}

impl EventListener for EventProxy {
    fn send_event(&self, event: AlacEvent) {
        match event {
            AlacEvent::Wakeup => {
                let _ = self.dirty_tx.try_send(());
            }
            AlacEvent::PtyWrite(text) => {
                let _ = self.pty_write_tx.try_send(text.into_bytes());
            }
            _ => {}
        }
    }
}

/// 可视网格中单个单元格的渲染快照。
#[derive(Debug, Clone)]
pub struct RenderCell {
    pub col: usize,
    pub ch: char,
    pub fg: Hsla,
    pub bg: Option<Hsla>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub wide: bool,
    pub wide_spacer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPos {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub start: GridPos,
    pub end: GridPos,
}

impl SelectionRange {
    pub fn ordered(self) -> (GridPos, GridPos) {
        if (self.start.row, self.start.col) <= (self.end.row, self.end.col) {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        }
    }

    pub fn contains(self, row: usize, col: usize) -> bool {
        let (a, b) = self.ordered();
        (row, col) >= (a.row, a.col) && (row, col) <= (b.row, b.col)
    }
}

/// 供 Element::paint 使用的一帧无锁快照。
#[derive(Debug, Clone)]
pub struct GridSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub lines: Vec<Vec<RenderCell>>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub cursor_visible: bool,
    pub display_offset: usize,
}

/// 线程安全的终端状态封装（alacritty_terminal + portable-pty + 16ms 合批节流 + 快照版本缓存）。
pub struct TerminalState {
    term: Arc<Mutex<Term<EventProxy>>>,
    pty: Arc<PtyHandle>,
    dirty_rx: Receiver<()>,
    cols: Mutex<usize>,
    rows: Mutex<usize>,
    selection: Mutex<Option<SelectionRange>>,
    throughput_samples: Arc<Mutex<VecDeque<(Instant, usize)>>>,
    generation: Arc<AtomicU64>,
    cached_snapshot: Mutex<Option<(u64, Arc<GridSnapshot>)>>,
}

impl TerminalState {
    pub fn spawn(config: PtyConfig) -> Result<Self> {
        let cols = config.cols.max(20) as usize;
        let rows = config.rows.max(5) as usize;
        let (pty, pty_rx) = PtyHandle::spawn(config)?;
        let pty = Arc::new(pty);

        let (dirty_tx, dirty_rx) = flume::bounded::<()>(4);
        let (pty_write_tx, pty_write_rx) = flume::bounded::<Vec<u8>>(64);

        let proxy = EventProxy {
            pty_write_tx,
            dirty_tx: dirty_tx.clone(),
        };

        let term_config = TermConfig {
            scrolling_history: 10_000,
            ..TermConfig::default()
        };
        let term = Arc::new(Mutex::new(Term::new(
            term_config,
            &TermSize { cols, rows },
            proxy,
        )));

        // 后台回写线程（处理终端设备状态查询如 DSR \x1b[6n）
        let pty_back = Arc::clone(&pty);
        std::thread::Builder::new()
            .name("term-pty-writeback".to_string())
            .spawn(move || {
                while let Ok(bytes) = pty_write_rx.recv() {
                    let _ = pty_back.write_bytes(&bytes);
                }
            })?;

        // 后台 VTE 解析 + 16ms 帧合并节流线程（主线程零阻塞）
        let term_bg = Arc::clone(&term);
        let throughput_samples: Arc<Mutex<VecDeque<(Instant, usize)>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(128)));
        let tp_bg = Arc::clone(&throughput_samples);
        let generation = Arc::new(AtomicU64::new(1));
        let gen_bg = Arc::clone(&generation);
        std::thread::Builder::new()
            .name("term-vte-parser".to_string())
            .spawn(move || {
                let mut parser: ansi::Processor = ansi::Processor::new();
                let mut last_notify = Instant::now() - Duration::from_millis(20);
                let mut pending_dirty = false;

                loop {
                    let wait = if pending_dirty {
                        Duration::from_millis(16).saturating_sub(last_notify.elapsed())
                    } else {
                        Duration::from_millis(100)
                    };

                    match pty_rx.recv_timeout(wait) {
                        Ok(chunk) => {
                            let mut total_bytes = chunk.len();
                            if let Ok(mut guard) = term_bg.lock() {
                                parser.advance(&mut *guard, &chunk);
                                // 一次尽可能排空已到达缓冲，进一步合批
                                while let Ok(more) = pty_rx.try_recv() {
                                    total_bytes += more.len();
                                    parser.advance(&mut *guard, &more);
                                }
                            }
                            gen_bg.fetch_add(1, Ordering::Release);
                            if let Ok(mut tp) = tp_bg.lock() {
                                let now = Instant::now();
                                tp.push_back((now, total_bytes));
                                while let Some((t, _)) = tp.front() {
                                    if now.duration_since(*t) > Duration::from_secs(3) {
                                        tp.pop_front();
                                    } else {
                                        break;
                                    }
                                }
                            }
                            pending_dirty = true;
                            if last_notify.elapsed() >= Duration::from_millis(16) {
                                let _ = dirty_tx.try_send(());
                                last_notify = Instant::now();
                                pending_dirty = false;
                            }
                        }
                        Err(flume::RecvTimeoutError::Timeout) => {
                            if pending_dirty {
                                let _ = dirty_tx.try_send(());
                                last_notify = Instant::now();
                                pending_dirty = false;
                            }
                        }
                        Err(flume::RecvTimeoutError::Disconnected) => {
                            let _ = dirty_tx.try_send(());
                            break;
                        }
                    }
                }
            })?;

        Ok(Self {
            term,
            pty,
            dirty_rx,
            cols: Mutex::new(cols),
            rows: Mutex::new(rows),
            selection: Mutex::new(None),
            throughput_samples,
            generation,
            cached_snapshot: Mutex::new(None),
        })
    }

    /// 每次终端网格/选区/滚动发生变化时递增，供 UI 跳过无变化帧的快照与文本解析。
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn dirty_receiver(&self) -> Receiver<()> {
        self.dirty_rx.clone()
    }

    pub fn write_bytes(&self, bytes: &[u8]) {
        self.scroll_to_bottom();
        let _ = self.pty.write_bytes(bytes);
    }

    pub fn resize(&self, cols: usize, rows: usize) {
        let cols = cols.max(10);
        let rows = rows.max(2);
        let mut c = self.cols.lock().unwrap();
        let mut r = self.rows.lock().unwrap();
        if *c == cols && *r == rows {
            return;
        }
        *c = cols;
        *r = rows;
        drop(c);
        drop(r);

        if let Ok(mut term) = self.term.lock() {
            term.resize(TermSize { cols, rows });
        }
        self.generation.fetch_add(1, Ordering::Release);
        let _ = self.pty.resize(cols as u16, rows as u16);
    }

    pub fn scroll_lines(&self, delta: i32) {
        if delta == 0 {
            return;
        }
        if let Ok(mut term) = self.term.lock() {
            term.scroll_display(Scroll::Delta(delta));
        }
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub fn scroll_to_bottom(&self) {
        let mut scrolled = false;
        if let Ok(mut term) = self.term.lock()
            && term.grid().display_offset() > 0
        {
            term.scroll_display(Scroll::Bottom);
            scrolled = true;
        }
        if scrolled {
            self.generation.fetch_add(1, Ordering::Release);
        }
    }

    pub fn set_selection(&self, sel: Option<SelectionRange>) {
        if let Ok(mut g) = self.selection.lock()
            && *g != sel
        {
            *g = sel;
            self.generation.fetch_add(1, Ordering::Release);
        }
    }

    pub fn selection(&self) -> Option<SelectionRange> {
        self.selection.lock().ok().and_then(|g| *g)
    }

    pub fn selected_text(&self) -> String {
        let Some(sel) = self.selection() else {
            return String::new();
        };
        let snap = self.snapshot_grid();
        let (start, end) = sel.ordered();
        let mut out = Vec::new();
        for (row_idx, line) in snap.lines.iter().enumerate() {
            if row_idx < start.row || row_idx > end.row {
                continue;
            }
            let mut s = String::new();
            for cell in line {
                if cell.wide_spacer {
                    continue;
                }
                // 宽字符（如中文）占两列，只要任一列落在选区内即纳入复制文本
                let hit = sel.contains(row_idx, cell.col)
                    || (cell.wide && sel.contains(row_idx, cell.col + 1));
                if hit {
                    s.push(cell.ch);
                }
            }
            out.push(s.trim_end().to_string());
        }
        out.join("\n")
    }

    /// 供三击选行计算当前行的选区范围。
    pub fn line_selection(&self, row: usize) -> Option<SelectionRange> {
        let cols = *self.cols.lock().ok()?;
        let rows = *self.rows.lock().ok()?;
        if row >= rows || cols == 0 {
            return None;
        }
        Some(SelectionRange {
            start: GridPos { row, col: 0 },
            end: GridPos {
                row,
                col: cols.saturating_sub(1),
            },
        })
    }

    /// 供双击选中光标所在词（支持中英文与路径字符）。
    pub fn word_selection(&self, pos: GridPos) -> Option<SelectionRange> {
        let snap = self.snapshot_grid();
        let line = snap.lines.get(pos.row)?;
        let is_sep = |c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '"' | '\'' | '`'
                )
        };
        let idx = line
            .iter()
            .position(|cell| cell.col == pos.col || (cell.wide && cell.col + 1 == pos.col))?;
        let target_sep = is_sep(line[idx].ch);
        let mut left = idx;
        while left > 0 && is_sep(line[left - 1].ch) == target_sep {
            left -= 1;
        }
        let mut right = idx;
        while right + 1 < line.len() && is_sep(line[right + 1].ch) == target_sep {
            right += 1;
        }
        let end_col = if line[right].wide {
            line[right].col + 1
        } else {
            line[right].col
        };
        Some(SelectionRange {
            start: GridPos {
                row: pos.row,
                col: line[left].col,
            },
            end: GridPos {
                row: pos.row,
                col: end_col,
            },
        })
    }

    pub fn is_app_cursor(&self) -> bool {
        self.term
            .lock()
            .map(|t| t.mode().contains(TermMode::APP_CURSOR))
            .unwrap_or(false)
    }

    pub fn is_bracketed_paste(&self) -> bool {
        self.term
            .lock()
            .map(|t| t.mode().contains(TermMode::BRACKETED_PASTE))
            .unwrap_or(false)
    }

    pub fn is_alive(&self) -> bool {
        self.pty.is_alive()
    }

    pub fn last_output_ms(&self) -> i64 {
        self.pty.last_output_ms()
    }

    pub fn pid(&self) -> Option<u32> {
        self.pty.pid()
    }

    pub fn shutdown(&self) {
        self.pty.shutdown();
    }

    /// 计算最近 2 秒内的实时估算输出速率（约 4 字节 ≈ 1 token），空闲时返回 None。
    pub fn live_tokens_per_sec(&self) -> Option<f32> {
        let now = Instant::now();
        let mut tp = self.throughput_samples.lock().ok()?;
        while let Some((t, _)) = tp.front() {
            if now.duration_since(*t) > Duration::from_secs(2) {
                tp.pop_front();
            } else {
                break;
            }
        }
        let total_bytes: usize = tp.iter().map(|(_, b)| *b).sum();
        if total_bytes < 16 {
            return None;
        }
        let elapsed = tp
            .front()
            .map(|(t, _)| now.duration_since(*t).as_secs_f32().max(0.4))
            .unwrap_or(1.0);
        let tps = (total_bytes as f32 / 4.0) / elapsed;
        if tps >= 0.5 { Some(tps) } else { None }
    }

    /// 读取当前终端可视区域的纯文本行（供顶部遥测解析 Model / Limit 等只读状态）。
    pub fn visible_text(&self) -> String {
        let rows = *self.rows.lock().unwrap();
        let Ok(term) = self.term.lock() else {
            return String::new();
        };
        let content = term.renderable_content();
        let display_offset = content.display_offset;
        let mut lines: Vec<String> = vec![String::new(); rows];
        for indexed in content.display_iter {
            let line_idx = indexed.point.line.0 + display_offset as i32;
            if line_idx < 0 || line_idx as usize >= rows {
                continue;
            }
            let cell = indexed.cell;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            lines[line_idx as usize].push(cell.c);
        }
        lines
            .into_iter()
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn snapshot_grid(&self) -> Arc<GridSnapshot> {
        let cur_gen = self.generation();
        if let Ok(cache) = self.cached_snapshot.lock()
            && let Some((cached_gen, ref snap)) = *cache
            && cached_gen == cur_gen
        {
            return Arc::clone(snap);
        }

        let cols = *self.cols.lock().unwrap();
        let rows = *self.rows.lock().unwrap();
        let sel = self.selection();

        let Ok(term) = self.term.lock() else {
            return Arc::new(GridSnapshot {
                cols,
                rows,
                lines: vec![Vec::new(); rows],
                cursor_row: 0,
                cursor_col: 0,
                cursor_visible: false,
                display_offset: 0,
            });
        };

        let content = term.renderable_content();
        let display_offset = content.display_offset;
        let cursor = content.cursor;
        let cursor_visible = term.mode().contains(TermMode::SHOW_CURSOR) && display_offset == 0;
        let cursor_row = (cursor.point.line.0 + display_offset as i32).max(0) as usize;
        let cursor_col = cursor.point.column.0;

        let mut lines: Vec<Vec<RenderCell>> = vec![Vec::with_capacity(cols); rows];
        let default_fg: Hsla = rgb(DEFAULT_FG_HEX).into();
        let default_bg: Hsla = rgb(DEFAULT_BG_HEX).into();
        let sel_bg: Hsla = {
            let mut c: Hsla = rgb(0x58a6ff).into();
            c.a = 0.28;
            c
        };

        for indexed in content.display_iter {
            let line_idx = indexed.point.line.0 + display_offset as i32;
            if line_idx < 0 || line_idx as usize >= rows {
                continue;
            }
            let r = line_idx as usize;
            let col = indexed.point.column.0;
            let cell = indexed.cell;
            let flags = cell.flags;

            let mut fg = resolve_color(cell.fg, true);
            let mut bg = if matches!(cell.bg, Color::Named(NamedColor::Background)) {
                None
            } else {
                Some(resolve_color(cell.bg, false))
            };

            if flags.contains(Flags::INVERSE) {
                let old_fg = fg;
                fg = bg.unwrap_or(default_bg);
                bg = Some(old_fg);
            }

            if let Some(s) = sel
                && s.contains(r, col)
            {
                bg = Some(sel_bg);
            }

            if flags.contains(Flags::DIM) {
                fg.a *= 0.65;
            }

            lines[r].push(RenderCell {
                col,
                ch: cell.c,
                fg: if flags.contains(Flags::HIDDEN) {
                    bg.unwrap_or(default_bg)
                } else {
                    fg
                },
                bg,
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.contains(Flags::UNDERLINE),
                wide: flags.contains(Flags::WIDE_CHAR),
                wide_spacer: flags.contains(Flags::WIDE_CHAR_SPACER),
            });
        }

        // 确保未使用行也保持默认前景引用（避免编译器未使用警告）
        let _ = default_fg;
        let _ = (Column(0), Line(0));

        let snap = Arc::new(GridSnapshot {
            cols,
            rows,
            lines,
            cursor_row,
            cursor_col,
            cursor_visible,
            display_offset,
        });
        if let Ok(mut cache) = self.cached_snapshot.lock() {
            *cache = Some((cur_gen, Arc::clone(&snap)));
        }
        snap
    }
}

fn resolve_color(color: Color, is_fg: bool) -> Hsla {
    match color {
        Color::Spec(c) => Rgba {
            r: f32::from(c.r) / 255.0,
            g: f32::from(c.g) / 255.0,
            b: f32::from(c.b) / 255.0,
            a: 1.0,
        }
        .into(),
        Color::Named(named) => named_color_to_hsla(named, is_fg),
        Color::Indexed(idx) => indexed_color_to_hsla(idx),
    }
}

fn named_color_to_hsla(named: NamedColor, is_fg: bool) -> Hsla {
    let hex = match named {
        NamedColor::Black => 0x1c202e,
        NamedColor::Red => 0xf85149,
        NamedColor::Green => 0x3fb950,
        NamedColor::Yellow => 0xd29922,
        NamedColor::Blue => 0x58a6ff,
        NamedColor::Magenta => 0xbc8cff,
        NamedColor::Cyan => 0x56d4dd,
        NamedColor::White => 0xb4bccf,
        NamedColor::BrightBlack => 0x6e7681,
        NamedColor::BrightRed => 0xff7b72,
        NamedColor::BrightGreen => 0x56d364,
        NamedColor::BrightYellow => 0xe3b341,
        NamedColor::BrightBlue => 0x79c0ff,
        NamedColor::BrightMagenta => 0xd2a8ff,
        NamedColor::BrightCyan => 0x76e3ea,
        NamedColor::BrightWhite => 0xffffff,
        NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::DimForeground => {
            DEFAULT_FG_HEX
        }
        NamedColor::Background => DEFAULT_BG_HEX,
        NamedColor::Cursor => 0x58a6ff,
        _ => {
            if is_fg {
                DEFAULT_FG_HEX
            } else {
                DEFAULT_BG_HEX
            }
        }
    };
    rgb(hex).into()
}

fn indexed_color_to_hsla(idx: u8) -> Hsla {
    match idx {
        0 => rgb(0x1c202e).into(),
        1 => rgb(0xf85149).into(),
        2 => rgb(0x3fb950).into(),
        3 => rgb(0xd29922).into(),
        4 => rgb(0x58a6ff).into(),
        5 => rgb(0xbc8cff).into(),
        6 => rgb(0x56d4dd).into(),
        7 => rgb(0xb4bccf).into(),
        8 => rgb(0x6e7681).into(),
        9 => rgb(0xff7b72).into(),
        10 => rgb(0x56d364).into(),
        11 => rgb(0xe3b341).into(),
        12 => rgb(0x79c0ff).into(),
        13 => rgb(0xd2a8ff).into(),
        14 => rgb(0x76e3ea).into(),
        15 => rgb(0xffffff).into(),
        16..=231 => {
            let n = idx - 16;
            let r = n / 36;
            let g = (n % 36) / 6;
            let b = n % 6;
            let to_u8 = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Rgba {
                r: f32::from(to_u8(r)) / 255.0,
                g: f32::from(to_u8(g)) / 255.0,
                b: f32::from(to_u8(b)) / 255.0,
                a: 1.0,
            }
            .into()
        }
        232..=255 => {
            let v = f32::from(8 + (idx - 232) * 10) / 255.0;
            Rgba {
                r: v,
                g: v,
                b: v,
                a: 1.0,
            }
            .into()
        }
    }
}
