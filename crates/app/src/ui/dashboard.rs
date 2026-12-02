use crate::state::{ViewportMode, WorkbenchView};
use crate::theme::Palette;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use workbench_core::model::SessionStatus;

/// Dashboard 遥测统计大盘（动态炫光 60s CPU/MEM 双曲线 + 项目活跃度 + 会话遥测表）。
pub fn render_dashboard(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let latest = view.telemetry.latest().copied();
    let cpu_str = latest
        .map(|s| format!("{:.1}%", s.cpu_percent))
        .unwrap_or_else(|| "--%".to_string());
    let mem_str = latest
        .map(|s| format!("{:.1} / {:.0} GB", s.mem_used_gb, s.mem_total_gb))
        .unwrap_or_else(|| "-- GB".to_string());
    let token_cost = format!(
        "{} · {}",
        view.active_usage.format_tokens(),
        view.active_usage.format_cost()
    );

    let project_rows: Vec<AnyElement> = view
        .projects
        .iter()
        .map(|p| {
            let st = view.git_statuses.get(&p.id);
            let branch = st.map(|s| s.branch.as_str()).unwrap_or("--");
            let add = st.map(|s| s.total_added).unwrap_or(0);
            let del = st.map(|s| s.total_deleted).unwrap_or(0);
            let files = st.map(|s| s.files.len()).unwrap_or(0);
            let sess_count = view
                .sessions
                .iter()
                .filter(|s| !s.ephemeral && s.project_id == p.id)
                .count();

            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(Palette::border_subtle())
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(Palette::text_primary())
                        .child(p.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        .child(
                            div()
                                .text_color(Palette::text_muted())
                                .child(branch.to_string()),
                        )
                        .child(
                            div()
                                .text_color(Palette::status_running())
                                .child(format!("+{add}")),
                        )
                        .child(
                            div()
                                .text_color(Palette::status_deleted())
                                .child(format!("-{del}")),
                        )
                        .child(
                            div()
                                .text_color(Palette::status_badge())
                                .child(format!("{files} files")),
                        )
                        .child(
                            div()
                                .text_color(Palette::text_muted())
                                .child(format!("{sess_count} 会话")),
                        ),
                )
                .into_any_element()
        })
        .collect();

    let session_rows: Vec<AnyElement> = view
        .sessions
        .iter()
        .map(|s| {
            let sid = s.id.clone();
            let proj_name = if s.ephemeral {
                "临时沙盒"
            } else {
                view.projects
                    .iter()
                    .find(|p| p.id == s.project_id)
                    .map(|p| p.name.as_str())
                    .unwrap_or("--")
            };
            let st_color = match s.status {
                SessionStatus::Running => Palette::status_running(),
                SessionStatus::Ready => Palette::status_ready(),
                SessionStatus::NeedsAttention => Palette::status_badge(),
                SessionStatus::Exited => Palette::status_deleted(),
            };
            div()
                .id(SharedString::from(format!("dash-sess-{}", s.id)))
                .cursor_pointer()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(Palette::border_subtle())
                .hover(|st| st.bg(Palette::bg_card_hover()))
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_session(&sid, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_color(Palette::text_primary())
                                .font_weight(FontWeight::MEDIUM)
                                .child(s.title.clone()),
                        )
                        .child(
                            div()
                                .text_color(Palette::text_muted())
                                .child(proj_name.to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_color(Palette::text_muted())
                                .child(
                                    s.model
                                        .clone()
                                        .unwrap_or_else(|| s.agent.display_name().to_string()),
                                ),
                        )
                        .child(
                            div()
                                .text_color(if s.worktree_path.is_some() {
                                    rgb(0x56d4dd).into()
                                } else {
                                    Palette::text_muted()
                                })
                                .child(if s.worktree_path.is_some() {
                                    "Worktree"
                                } else {
                                    "主工作树"
                                }),
                        )
                        .child(div().text_color(st_color).child(format!("● {}", s.status.label()))),
                )
                .into_any_element()
        })
        .collect();

    div()
        .id("dashboard-scroll")
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Palette::text_primary())
                .child("Dashboard · 本机硬件与多 Agent 遥测大盘"),
        )
        .child(
            div()
                .w_full()
                .flex()
                .gap_3()
                .child(kpi_card("实时 CPU 负载", cpu_str, "sysinfo 每秒后台采样"))
                .child(kpi_card("已用物理内存", mem_str, "macOS 实时内存占用"))
                .child(kpi_card(
                    "活跃 / 运行中会话",
                    format!("{} / {}", view.sessions.len(), view.running_session_count()),
                    "覆盖全部已挂载本地仓库",
                ))
                .child(kpi_card(
                    "Token · 估算费用",
                    token_cost,
                    "只读解析本地日志 · 无数据时降级 --",
                )),
        )
        // 独立局部重绘的动态炫光系统负载卡片（与左上角 BrandGlareView 同源极光 + 扫光 + 底边光刃）
        .child(view.load_chart.clone())
        .child(
            div()
                .rounded(px(8.))
                .bg(Palette::bg_card())
                .border_1()
                .border_color(Palette::border_subtle())
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(Palette::border_subtle())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Palette::text_primary())
                        .child("项目 Git 变更与会话数汇总"),
                )
                .children(project_rows),
        )
        .child(
            div()
                .rounded(px(8.))
                .bg(Palette::bg_card())
                .border_1()
                .border_color(Palette::border_subtle())
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(Palette::border_subtle())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Palette::text_primary())
                        .child("会话列表（点击直接定位终端）"),
                )
                .children(session_rows),
        )
}

/// 独立的系统负载动态炫光卡片实体：与左上角 BrandGlareView 保持同源动态极光、斜向镜面扫光与底边流动光刃；
/// 仅在窗口激活且位于 Dashboard 模式时以 20fps 局部重绘，切离 Dashboard 或窗口失焦时自动休眠。
pub struct SystemLoadCardView {
    phase: f32,
    window_active: Arc<AtomicBool>,
    parent: WeakEntity<WorkbenchView>,
}

impl SystemLoadCardView {
    pub fn new(parent: WeakEntity<WorkbenchView>, cx: &mut Context<Self>) -> Self {
        let window_active = Arc::new(AtomicBool::new(true));
        let active_bg = Arc::clone(&window_active);
        let parent_bg = parent.clone();

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            let is_active = active_bg.load(Ordering::Relaxed);
            let is_dashboard = parent_bg
                .read_with(cx, |view, _| view.mode == ViewportMode::Dashboard)
                .unwrap_or(false);
            let wait = if is_active && is_dashboard {
                Duration::from_millis(50)
            } else {
                Duration::from_millis(250)
            };
            cx.background_executor().timer(wait).await;
            if !active_bg.load(Ordering::Relaxed) {
                continue;
            }
            let still_dashboard = parent_bg
                .read_with(cx, |view, _| view.mode == ViewportMode::Dashboard)
                .unwrap_or(false);
            if !still_dashboard {
                continue;
            }
            let res = this.update(cx, |view, cx| {
                view.phase = (view.phase + 0.085) % (std::f32::consts::TAU * 64.0);
                cx.notify();
            });
            if res.is_err() {
                break;
            }
        })
        .detach();

        Self {
            phase: 0.0,
            window_active,
            parent,
        }
    }
}

impl Render for SystemLoadCardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window_active
            .store(window.is_window_active(), Ordering::Relaxed);

        let (cpu_series, mem_series, latest, sample_count) = self
            .parent
            .upgrade()
            .map(|parent| {
                let v = parent.read(cx);
                let cpu: Vec<f32> = v.telemetry.samples().iter().map(|s| s.cpu_percent).collect();
                let mem: Vec<f32> = v
                    .telemetry
                    .samples()
                    .iter()
                    .map(|s| ((s.mem_used_gb / s.mem_total_gb.max(1.0)) * 100.0) as f32)
                    .collect();
                (cpu, mem, v.telemetry.latest().copied(), v.telemetry.len())
            })
            .unwrap_or_default();

        render_system_load_card(self.phase, cpu_series, mem_series, latest, sample_count)
    }
}

/// 与左上角 `BrandGlareView` 风格完全统一的系统负载动态卡片。
fn render_system_load_card(
    phase: f32,
    cpu_series: Vec<f32>,
    mem_series: Vec<f32>,
    latest: Option<workbench_core::model::SystemTelemetrySample>,
    sample_count: usize,
) -> impl IntoElement {
    let cpu_str = latest
        .map(|s| format!("{:.1}%", s.cpu_percent))
        .unwrap_or_else(|| "--%".to_string());
    let mem_str = latest
        .map(|s| format!("{:.1} / {:.0} GB", s.mem_used_gb, s.mem_total_gb))
        .unwrap_or_else(|| "-- GB".to_string());
    let cpu_peak = cpu_series.iter().copied().fold(0.0_f32, f32::max);
    let mem_pct_str = mem_series
        .last()
        .copied()
        .map(|v| format!("{v:.1}%"))
        .unwrap_or_else(|| "--%".to_string());

    // 复用左上角 `»` 标志同款呼吸亮色
    let pulse = (phase * 1.1).sin() * 0.5 + 0.5;
    let mut chevron_color: Hsla = rgb(0x58a6ff).into();
    chevron_color.l = 0.62 + pulse * 0.14;

    let mut pill_bg: Hsla = rgb(0xffffff).into();
    pill_bg.a = 0.04;
    let mut pill_border: Hsla = rgb(0xffffff).into();
    pill_border.a = 0.09;

    div()
        .relative()
        .w_full()
        .rounded(px(10.))
        .bg(Palette::bg_card())
        .border_1()
        .border_color(Palette::border_subtle())
        .overflow_hidden()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        // 底层全卡片动态炫光（与左上角 BrandGlareView 同款：漂浮青蓝/紫罗兰极光 + 斜向镜面扫光 + 底边流动光刃）
        .child(render_card_aurora_backdrop(phase))
        // 前景顶栏（呼吸 `»` + 标题 + 玻璃态 CPU/MEM 实时胶囊）
        .child(
            div()
                .relative()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(chevron_color)
                                .child("»"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .child("系统负载"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child("60 秒实时遥测"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(3.))
                                .rounded_full()
                                .bg(pill_bg)
                                .border_1()
                                .border_color(pill_border)
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_xs()
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_full()
                                        .bg(rgb(0x39c5cf)),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0x58a6ff))
                                        .child(format!("CPU {cpu_str}")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(Palette::text_muted())
                                        .child(format!("峰 {cpu_peak:.0}%")),
                                ),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(3.))
                                .rounded_full()
                                .bg(pill_bg)
                                .border_1()
                                .border_color(pill_border)
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_xs()
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_full()
                                        .bg(rgb(0xa371f7)),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xb88ae8))
                                        .child(format!("MEM {mem_pct_str}")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(Palette::text_muted())
                                        .child(mem_str),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(Palette::text_muted())
                                .child(format!("{sample_count} / 60s")),
                        ),
                ),
        )
        // 前景自适应宽度主图表区（无多余深色套框，通透叠加在流动极光之上）
        .child(
            div()
                .relative()
                .w_full()
                .flex()
                .items_stretch()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(30.))
                        .h(px(164.))
                        .py(px(4.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .text_size(px(10.))
                        .text_color(Palette::text_muted())
                        .child("100%")
                        .child("50%")
                        .child("0%"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(164.))
                        .child(render_dual_chart(cpu_series, mem_series, phase)),
                ),
        )
        // 底部时间刻度尺
        .child(
            div()
                .relative()
                .w_full()
                .pl(px(38.))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(10.))
                .text_color(Palette::text_muted())
                .child("-60s")
                .child("-45s")
                .child("-30s")
                .child("-15s")
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0x39c5cf))
                        .child("NOW"),
                ),
        )
}

/// 卡片底层动态极光画布：完全复刻左上角 `BrandGlareView` 的漂浮双色极光 + 斜向镜面扫光 + 底边流动光刃。
fn render_card_aurora_backdrop(phase: f32) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| phase,
        move |bounds, phase, window, _cx| {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 16.0 || h < 16.0 {
                return;
            }
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;

            // 1. 漂浮双色极光光晕（青蓝 #39c5cf + 紫罗兰 #a371f7，多层柔和椭圆，无硬边）
            let base_r1 = (w * 0.24).clamp(110.0, 260.0);
            let x1 = cx + (phase * 0.55).cos() * (w * 0.28);
            let y1 = cy + (phase * 0.42).sin() * (h * 0.18);
            for layer in 0..5 {
                let scale = 1.0 - layer as f32 * 0.16;
                let r = base_r1 * scale;
                let ry = (r * 0.52).min(h * 0.72);
                let mut c: Hsla = rgb(0x39c5cf).into();
                c.a = 0.022 + layer as f32 * 0.012;
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(x1 - r), px(y1 - ry)),
                            size(px(r * 2.0), px(ry * 2.0)),
                        ),
                        c,
                    )
                    .corner_radii(px(ry)),
                );
            }

            let base_r2 = (w * 0.22).clamp(100.0, 240.0);
            let x2 = cx - (phase * 0.46).cos() * (w * 0.30);
            let y2 = cy - (phase * 0.52).sin() * (h * 0.16);
            for layer in 0..5 {
                let scale = 1.0 - layer as f32 * 0.16;
                let r = base_r2 * scale;
                let ry = (r * 0.52).min(h * 0.72);
                let mut c: Hsla = rgb(0xa371f7).into();
                c.a = 0.022 + layer as f32 * 0.011;
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(x2 - r), px(y2 - ry)),
                            size(px(r * 2.0), px(ry * 2.0)),
                        ),
                        c,
                    )
                    .corner_radii(px(ry)),
                );
            }

            // 2. 斜向镜面炫光扫光（周期性平滑横穿整张卡片）
            let cycle = (phase * 0.36) % 2.8;
            if cycle < 1.35 {
                let t = cycle / 1.35;
                let bx = ox - 120.0 + t * (w + 240.0);
                let env = (std::f32::consts::PI * t).sin();
                let slant = h * 0.36;

                let mut halo_col: Hsla = rgb(0x58a6ff).into();
                halo_col.a = 0.075 * env;
                let mut halo = PathBuilder::fill();
                halo.move_to(point(px(bx - 42.0), px(oy)));
                halo.line_to(point(px(bx + 42.0), px(oy)));
                halo.line_to(point(px(bx + 42.0 - slant), px(oy + h)));
                halo.line_to(point(px(bx - 42.0 - slant), px(oy + h)));
                halo.close();
                if let Ok(path) = halo.build() {
                    window.paint_path(path, halo_col);
                }

                let mut core_col: Hsla = rgb(0xffffff).into();
                core_col.a = 0.11 * env;
                let mut core = PathBuilder::fill();
                core.move_to(point(px(bx - 8.0), px(oy)));
                core.line_to(point(px(bx + 8.0), px(oy)));
                core.line_to(point(px(bx + 8.0 - slant), px(oy + h)));
                core.line_to(point(px(bx - 8.0 - slant), px(oy + h)));
                core.close();
                if let Ok(path) = core.build() {
                    window.paint_path(path, core_col);
                }
            }

            // 3. 底边流动光刃（与左上角品牌区底边完全一致的 1.5px 能量脉冲）
            let edge_t = ((phase * 0.55).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let edge_w = (w * 0.36).clamp(120.0, 380.0);
            let edge_x = ox + edge_t * (w - edge_w);
            let mut edge_glow: Hsla = rgb(0x39c5cf).into();
            edge_glow.a = 0.22;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(edge_x - 10.0), px(oy + h - 3.0)),
                        size(px(edge_w + 20.0), px(3.0)),
                    ),
                    edge_glow,
                )
                .corner_radii(px(1.5)),
            );
            let mut edge_col: Hsla = rgb(0x58a6ff).into();
            edge_col.a = 0.58;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(edge_x), px(oy + h - 1.5)),
                        size(px(edge_w), px(1.5)),
                    ),
                    edge_col,
                )
                .corner_radii(px(1.)),
            );
        },
    )
    .absolute()
    .inset_0()
}

/// 将离散采样点通过 Catmull-Rom 样条插值为顺滑曲线坐标点，并将 Y 钳制在画布安全区内避免过冲。
fn smooth_spline_points(pts: &[(f32, f32)], min_y: f32, max_y: f32) -> Vec<(f32, f32)> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let subdivs = 5usize;
    let mut out = Vec::with_capacity((n - 1) * subdivs + 1);
    for i in 0..(n - 1) {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < n { pts[i + 2] } else { pts[n - 1] };
        for s in 0..subdivs {
            let t = s as f32 / subdivs as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1.0)
                    + (-p0.0 + p2.0) * t
                    + (2.0 * p0.0 - 5.0 * p1.0 + 4.0 * p2.0 - p3.0) * t2
                    + (-p0.0 + 3.0 * p1.0 - 3.0 * p2.0 + p3.0) * t3);
            let y = 0.5
                * ((2.0 * p1.1)
                    + (-p0.1 + p2.1) * t
                    + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2
                    + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3);
            out.push((x, y.clamp(min_y, max_y)));
        }
    }
    if let Some(&last) = pts.last() {
        out.push(last);
    }
    out
}

/// 自适应宽度的通透双曲线画布（极简细线网格 + 青蓝 CPU / 紫罗兰 MEM 柔光样条 + 呼吸实时信标）。
fn render_dual_chart(cpu: Vec<f32>, mem: Vec<f32>, phase: f32) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (cpu.clone(), mem.clone(), phase),
        move |bounds, (cpu_pts, mem_pts, phase), window, _cx| {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 12.0 || h < 12.0 {
                return;
            }

            let pad_x = 6.0_f32;
            let pad_top = 10.0_f32;
            let pad_bottom = 8.0_f32;
            let plot_x = ox + pad_x;
            let plot_w = (w - pad_x * 2.0).max(1.0);
            let plot_y = oy + pad_top;
            let plot_h = (h - pad_top - pad_bottom).max(1.0);
            let baseline_y = plot_y + plot_h;

            let val_to_y = |v: f32| -> f32 {
                let pct = v.clamp(0.0, 100.0) / 100.0;
                plot_y + (1.0 - pct) * plot_h
            };

            // 1. 极简通透参考细线（100% / 50% / 0%）
            let mut grid_col: Hsla = rgb(0xffffff).into();
            grid_col.a = 0.065;
            for lvl in [0.0_f32, 0.5, 1.0] {
                let gy = plot_y + lvl * plot_h;
                window.paint_quad(fill(
                    Bounds::new(point(px(plot_x), px(gy - 0.5)), size(px(plot_w), px(1.0))),
                    grid_col,
                ));
            }

            let map_series = |pts: &[f32]| -> Vec<(f32, f32)> {
                let n = pts.len();
                if n < 2 {
                    return Vec::new();
                }
                let denom = (n - 1) as f32;
                pts.iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        let x = plot_x + (i as f32 / denom) * plot_w;
                        let y = val_to_y(v);
                        (x, y)
                    })
                    .collect()
            };

            let paint_series = |raw_pts: &[(f32, f32)],
                                main_hex: u32,
                                highlight_hex: u32,
                                area_alpha: f32,
                                window: &mut Window| {
                if raw_pts.len() < 2 {
                    return;
                }
                let smooth = smooth_spline_points(raw_pts, plot_y, baseline_y);
                let first_x = smooth[0].0;
                let last_x = smooth[smooth.len() - 1].0;

                // 单层极清透面积填充（干净不浑浊，与底部的流动极光自然融合）
                let mut area = PathBuilder::fill();
                area.move_to(point(px(first_x), px(baseline_y)));
                for &(x, y) in &smooth {
                    area.line_to(point(px(x), px(y)));
                }
                area.line_to(point(px(last_x), px(baseline_y)));
                area.close();
                if let Ok(path) = area.build() {
                    let mut c: Hsla = rgb(main_hex).into();
                    c.a = area_alpha;
                    window.paint_path(path, c);
                }

                // 柔和四层发光曲线（外晕 -> 中辉光 -> 清晰主线 -> 亮芯）
                let passes: [(f32, u32, f32); 4] = [
                    (6.0, main_hex, 0.08),
                    (3.0, main_hex, 0.22),
                    (1.8, main_hex, 0.94),
                    (0.8, highlight_hex, 0.65),
                ];
                for (stroke_w, hex, alpha) in passes {
                    let mut builder = PathBuilder::stroke(px(stroke_w));
                    for (idx, &(x, y)) in smooth.iter().enumerate() {
                        if idx == 0 {
                            builder.move_to(point(px(x), px(y)));
                        } else {
                            builder.line_to(point(px(x), px(y)));
                        }
                    }
                    if let Ok(path) = builder.build() {
                        let mut c: Hsla = rgb(hex).into();
                        c.a = alpha;
                        window.paint_path(path, c);
                    }
                }
            };

            let mem_raw = map_series(&mem_pts);
            let cpu_raw = map_series(&cpu_pts);

            // MEM 使用极光紫罗兰 (#a371f7)，CPU 使用极光青蓝 (#58a6ff + #79e8f0)，与左上角品牌光晕完全一致
            paint_series(&mem_raw, 0xa371f7, 0xd8b4fe, 0.055, window);
            paint_series(&cpu_raw, 0x58a6ff, 0x79e8f0, 0.095, window);

            // 呼吸脉动实时信标（与左上角 `»` 同频脉动）
            let pulse = (phase * 1.4).sin() * 0.5 + 0.5;
            let paint_beacon = |pt: (f32, f32), hex: u32, window: &mut Window| {
                let (bx, by) = pt;
                let outer_r = 7.0 + pulse * 3.5;
                let mut outer: Hsla = rgb(hex).into();
                outer.a = 0.26 - pulse * 0.12;
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(bx - outer_r), px(by - outer_r)),
                            size(px(outer_r * 2.0), px(outer_r * 2.0)),
                        ),
                        outer,
                    )
                    .corner_radii(px(outer_r)),
                );
                let mut mid: Hsla = rgb(hex).into();
                mid.a = 0.55;
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(bx - 4.0), px(by - 4.0)), size(px(8.0), px(8.0))),
                        mid,
                    )
                    .corner_radii(px(4.0)),
                );
                let mut core: Hsla = rgb(0xffffff).into();
                core.a = 0.95;
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(bx - 1.8), px(by - 1.8)), size(px(3.6), px(3.6))),
                        core,
                    )
                    .corner_radii(px(1.8)),
                );
            };

            if let Some(&last_mem) = mem_raw.last() {
                paint_beacon(last_mem, 0xa371f7, window);
            }
            if let Some(&last_cpu) = cpu_raw.last() {
                paint_beacon(last_cpu, 0x39c5cf, window);
            }
        },
    )
    .size_full()
}

fn kpi_card(title: &'static str, value: String, subtitle: &'static str) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .p_3()
        .rounded(px(8.))
        .bg(Palette::bg_card())
        .border_1()
        .border_color(Palette::border_subtle())
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_xs().text_color(Palette::text_muted()).child(title))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Palette::text_primary())
                .truncate()
                .child(value),
        )
        .child(
            div()
                .text_xs()
                .text_color(Palette::text_muted())
                .truncate()
                .child(subtitle),
        )
}
