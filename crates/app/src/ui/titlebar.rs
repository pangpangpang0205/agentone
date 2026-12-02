use crate::state::{ViewportMode, WorkbenchView};
use crate::theme::Palette;
use crate::ui::provider_icon::render_provider_icon;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use workbench_core::model::{AgentKind, SessionStatus};

/// 顶部一体化标题栏（高度 38px：左 `branch*` + 中一体化遥测胶囊 + 右 CPU Sparkline / MEM / 图标）。
pub fn render_titlebar(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let (branch_name, dirty) = view
        .active_git_status()
        .map(|st| (st.branch.clone(), st.dirty))
        .unwrap_or_else(|| ("--".to_string(), false));

    let active_sess = view.active_session();
    let is_ephemeral = active_sess.is_some_and(|s| s.ephemeral);
    let is_running = active_sess.is_some_and(|s| s.status == SessionStatus::Running);
    let active_agent = active_sess
        .map(|s| s.agent)
        .unwrap_or(AgentKind::Antigravity);

    let model_text = view
        .active_usage
        .model
        .clone()
        .or_else(|| active_sess.and_then(|s| s.model.clone()))
        .unwrap_or_else(|| "--".to_string());
    let effort_text = view.active_usage.effort.clone();

    let pct_5h = view.active_usage.window_5h_pct;
    let pct_7d = view.active_usage.window_7d_pct;
    let reset_5h = view.active_usage.window_5h_reset.clone();
    let reset_7d = view.active_usage.window_7d_reset.clone();

    let tokens_str = view.active_usage.format_tokens();
    let cost_str = view.active_usage.format_cost();
    let speed_str = view.active_usage.format_speed();

    let latest_sys = view.telemetry.latest().copied();
    let cpu_label = latest_sys
        .map(|s| format!("{:>2.0}%", s.cpu_percent))
        .unwrap_or_else(|| "--%".to_string());
    let mem_label = latest_sys
        .map(|s| format!("{:.1}G", s.mem_used_gb))
        .unwrap_or_else(|| "--G".to_string());

    let cpu_points: Vec<f32> = view
        .telemetry
        .samples()
        .iter()
        .map(|s| s.cpu_percent)
        .collect();

    let is_diff = view.mode == ViewportMode::FilesDiff;
    let is_sidebar_open = !view.sidebar_collapsed;

    TitleBar::new()
        .h(px(38.))
        .bg(Palette::bg_sidebar())
        .border_b_1()
        .border_color(Palette::border_subtle())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .pr_3()
                .gap_3()
                // 左侧区：macOS 风格 Toggle Sidebar 按钮 + `⎇ main *`
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(render_sidebar_toggle_button(is_sidebar_open, cx))
                        .child(if is_ephemeral {
                            div()
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(5.))
                                .bg(Palette::accent_soft_bg())
                                .border_1()
                                .border_color(Palette::border_active())
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_xs()
                                .text_color(Palette::speed_cyan())
                                .child("⚡ 临时沙盒")
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.))
                                .text_xs()
                                .text_color(Palette::branch_purple())
                                .child("⎇")
                                .child(branch_name)
                                .when(dirty, |el| {
                                    el.child(
                                        div()
                                            .text_color(Palette::status_badge())
                                            .font_weight(FontWeight::BOLD)
                                            .child("*"),
                                    )
                                })
                                .into_any_element()
                        }),
                )
                // 中间一体化遥测胶囊条（模型+强度 | 5h/7d 迷你圆环 | Token·费用 | 速率）
                .child(
                    div()
                        .h(px(26.))
                        .px(px(10.))
                        .rounded(px(7.))
                        .bg(Palette::bg_card())
                        .border_1()
                        .border_color(Palette::border_subtle())
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .text_xs()
                        // 段 1：活跃点阵 + Provider + 模型名 + 推理强度
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_color(if is_running {
                                            Palette::status_running_blue()
                                        } else {
                                            Palette::text_muted()
                                        })
                                        .child("⠿"),
                                )
                                .child(render_provider_icon(active_agent, 13.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(Palette::text_primary())
                                        .child(model_text),
                                )
                                .when_some(effort_text, |el, eff| {
                                    el.child(
                                        div()
                                            .h(px(15.))
                                            .px(px(4.))
                                            .rounded(px(3.))
                                            .bg(Palette::accent_soft_bg())
                                            .border_1()
                                            .border_color(Palette::border_active())
                                            .flex()
                                            .items_center()
                                            .text_size(px(9.5))
                                            .text_color(Palette::accent_primary())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(eff),
                                    )
                                }),
                        )
                        .child(capsule_divider())
                        // 段 2：5h & 7d 迷你环形进度 + 百分比 + 重置倒计时
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(render_quota_ring_item(
                                    "5h",
                                    pct_5h,
                                    reset_5h,
                                    Palette::accent_primary(),
                                ))
                                .child(capsule_divider())
                                .child(render_quota_ring_item(
                                    "7d",
                                    pct_7d,
                                    reset_7d,
                                    Palette::status_running(),
                                )),
                        )
                        .child(capsule_divider())
                        // 段 3：Token · 费用 | 实时输出速率
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_color(Palette::token_amber())
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(tokens_str),
                                )
                                .child(div().text_color(Palette::text_muted()).child("·"))
                                .child(
                                    div()
                                        .text_color(Palette::cost_coral())
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(cost_str),
                                )
                                .child(capsule_divider())
                                .child(
                                    div()
                                        .text_color(Palette::speed_cyan())
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(speed_str),
                                ),
                        ),
                )
                // 右侧系统区：CPU xx% + Sparkline · MEM xx.xG | 工具图标
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("tb-sys-monitor")
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .px_2()
                                .py(px(3.))
                                .rounded(px(6.))
                                .hover(|s| s.bg(Palette::bg_card()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_mode(ViewportMode::Dashboard, cx);
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .child("CPU"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(Palette::text_primary())
                                        .child(cpu_label),
                                )
                                .child(render_sparkline(cpu_points, px(44.), px(14.)))
                                .child(div().text_xs().text_color(Palette::text_muted()).child("·"))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .child("MEM"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(Palette::text_primary())
                                        .child(mem_label),
                                ),
                        )
                        .child(capsule_divider())
                        .child(
                            div()
                                .id("tb-gemini-bridge")
                                .cursor_pointer()
                                .h(px(24.))
                                .px(px(8.))
                                .rounded(px(6.))
                                .bg(if view.show_gemini_bridge_modal {
                                    Palette::bg_active()
                                } else {
                                    Palette::bg_card()
                                })
                                .border_1()
                                .border_color(if view.show_gemini_bridge_modal {
                                    Palette::border_active()
                                } else {
                                    Palette::border_subtle()
                                })
                                .hover(|s| {
                                    s.bg(Palette::bg_active())
                                        .border_color(Palette::border_active())
                                })
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Palette::text_primary())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_gemini_bridge_modal(cx);
                                }))
                                .child(render_provider_icon(AgentKind::GeminiCli, 12.))
                                .child("Gemini"),
                        )
                        .child(
                            div()
                                .id("tb-toggle-diff")
                                .cursor_pointer()
                                .w(px(24.))
                                .h(px(24.))
                                .rounded(px(5.))
                                .bg(if is_diff {
                                    Palette::bg_active()
                                } else {
                                    gpui_kit::transparent_black()
                                })
                                .hover(|s| s.bg(Palette::bg_card()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(if is_diff {
                                    Palette::accent_primary()
                                } else {
                                    Palette::text_muted()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_mode(ViewportMode::FilesDiff, cx);
                                }))
                                .child("▤"),
                        )
                ),
        )
}

struct SidebarTooltip;

impl Render for SidebarTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(9.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(rgb(0x21242d))
            .border_1()
            .border_color(Palette::border_subtle())
            .shadow_md()
            .text_xs()
            .text_color(Palette::text_primary())
            .child("Toggle Sidebar (⌃⌘S)")
    }
}

/// 仿 macOS / Gemini 顶栏左侧圆形 Toggle Sidebar 按钮（带矢量 sidebar.left 图标与悬停提示）。
fn render_sidebar_toggle_button(
    is_sidebar_open: bool,
    cx: &mut Context<WorkbenchView>,
) -> impl IntoElement {
    let mut glass_bg: Hsla = rgb(0xffffff).into();
    glass_bg.a = if is_sidebar_open { 0.08 } else { 0.0 };
    let mut glass_hover: Hsla = rgb(0xffffff).into();
    glass_hover.a = 0.14;
    let mut glass_border: Hsla = rgb(0xffffff).into();
    glass_border.a = if is_sidebar_open { 0.14 } else { 0.0 };
    let mut glass_border_hover: Hsla = rgb(0xffffff).into();
    glass_border_hover.a = 0.24;

    let icon_color = if is_sidebar_open {
        Palette::text_primary()
    } else {
        Palette::text_muted()
    };

    div()
        .id("tb-toggle-sidebar")
        .cursor_pointer()
        .w(px(26.))
        .h(px(26.))
        .rounded_full()
        .bg(glass_bg)
        .border_1()
        .border_color(glass_border)
        .hover(move |s| s.bg(glass_hover).border_color(glass_border_hover))
        .flex()
        .items_center()
        .justify_center()
        .tooltip(|_window, cx| cx.new(|_| SidebarTooltip).into())
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_sidebar(cx);
        }))
        .child(render_sidebar_icon(is_sidebar_open, icon_color))
}

/// 矢量绘制 macOS `sidebar.left` 图标（圆角外框 + 左侧分栏线）。
fn render_sidebar_icon(is_open: bool, color: Hsla) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (is_open, color),
        move |bounds, (is_open, color), window, _cx| {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();

            // 外框（圆角矩形描边）
            window.paint_quad(
                outline(
                    Bounds::new(point(px(ox), px(oy)), size(px(w), px(h))),
                    color,
                    BorderStyle::Solid,
                )
                .border_widths(px(1.35))
                .corner_radii(px(3.2)),
            );

            // 侧边栏展开时给左侧栏加一层极柔和的微亮填充
            let split_x = ox + (w * 0.36).round();
            if is_open {
                let mut fill_col = color;
                fill_col.a *= 0.22;
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(ox + 1.5), px(oy + 1.5)),
                            size(px((split_x - ox - 1.5).max(1.0)), px((h - 3.0).max(1.0))),
                        ),
                        fill_col,
                    )
                    .corner_radii(px(1.6)),
                );
            }

            // 左侧分栏竖线
            window.paint_quad(fill(
                Bounds::new(
                    point(px(split_x - 0.65), px(oy + 1.5)),
                    size(px(1.3), px((h - 3.0).max(1.0))),
                ),
                color,
            ));
        },
    )
    .w(px(14.))
    .h(px(12.))
}

fn capsule_divider() -> impl IntoElement {
    div().w(px(1.)).h(px(12.)).bg(Palette::border_subtle())
}

fn render_quota_ring_item(
    label: &'static str,
    pct: Option<u8>,
    reset: Option<String>,
    ring_color: Hsla,
) -> impl IntoElement {
    let pct_val = pct.unwrap_or(0);
    let pct_str = pct
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "--".to_string());

    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .child(render_mini_ring(pct_val, pct.is_some(), ring_color))
        .child(div().text_color(Palette::text_muted()).child(label))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(Palette::text_primary())
                .child(pct_str),
        )
        .when_some(reset, |el, r| {
            el.child(
                div()
                    .text_size(px(11.))
                    .text_color(Palette::text_muted())
                    .child(r),
            )
        })
}

/// 基于 GPUI canvas 绘制 13x13 迷你环形进度条。
fn render_mini_ring(pct: u8, active: bool, color: Hsla) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (pct, active),
        move |bounds, (pct, active), window, _cx| {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r = (w.min(h) * 0.5) - 1.5;

            // 底环
            let mut bg = PathBuilder::stroke(px(1.6));
            let steps = 24usize;
            for i in 0..=steps {
                let a = (i as f32 / steps as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
                if i == 0 {
                    bg.move_to(pt);
                } else {
                    bg.line_to(pt);
                }
            }
            if let Ok(path) = bg.build() {
                window.paint_path(path, Palette::border_subtle());
            }

            // 进度弧
            if active && pct > 0 {
                let frac = (pct as f32 / 100.0).clamp(0.02, 1.0);
                let arc_steps = ((steps as f32 * frac).ceil() as usize).max(2);
                let mut fg = PathBuilder::stroke(px(1.8));
                for i in 0..=arc_steps {
                    let a = (i as f32 / arc_steps as f32) * frac * std::f32::consts::TAU
                        - std::f32::consts::FRAC_PI_2;
                    let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
                    if i == 0 {
                        fg.move_to(pt);
                    } else {
                        fg.line_to(pt);
                    }
                }
                if let Ok(path) = fg.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .w(px(13.))
    .h(px(13.))
}

/// 基于 GPUI canvas 绘制实时 CPU 迷你折线图（Sparkline）。
pub fn render_sparkline(values: Vec<f32>, width: Pixels, height: Pixels) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| values.clone(),
        move |bounds, pts, window, _cx| {
            if pts.len() < 2 {
                return;
            }
            let mut builder = PathBuilder::stroke(px(1.35));
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            let origin_x: f32 = bounds.origin.x.into();
            let origin_y: f32 = bounds.origin.y.into();
            let count = pts.len();

            for (i, &val) in pts.iter().enumerate() {
                let x = origin_x + (i as f32 / (count - 1) as f32) * w;
                let clamped = val.clamp(0.0, 100.0);
                let y = origin_y + h - (clamped / 100.0) * (h - 2.0) - 1.0;
                if i == 0 {
                    builder.move_to(point(px(x), px(y)));
                } else {
                    builder.line_to(point(px(x), px(y)));
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, Palette::accent_primary());
            }
        },
    )
    .w(width)
    .h(height)
}

/// 独立的顶栏流光动画实体：仅自身 20fps 局部重绘，不触发根视图重建；窗口失焦时自动暂停。
pub struct TitlebarGlowView {
    phase: f32,
    window_active: Arc<AtomicBool>,
}

impl TitlebarGlowView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let window_active = Arc::new(AtomicBool::new(true));
        let active_bg = Arc::clone(&window_active);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            let is_active = active_bg.load(Ordering::Relaxed);
            let wait = if is_active {
                Duration::from_millis(50)
            } else {
                Duration::from_millis(250)
            };
            cx.background_executor().timer(wait).await;
            if !active_bg.load(Ordering::Relaxed) {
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
        }
    }
}

impl Render for TitlebarGlowView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.window_active
            .store(window.is_window_active(), Ordering::Relaxed);
        render_titlebar_flow_glow(self.phase)
    }
}

/// 顶栏底边炫酷流光特效（非阻塞叠加层，中心精确对齐 38px 标题栏底线）。
pub fn render_titlebar_flow_glow(phase: f32) -> impl IntoElement {
    div()
        .absolute()
        .top(px(26.))
        .left_0()
        .right_0()
        .h(px(24.))
        .child(
            canvas(
                move |_bounds, _window, _cx| phase,
                move |bounds, phase, window, _cx| {
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    if w <= 1.0 {
                        return;
                    }
                    let cy = oy + h * 0.5;

                    // 1. 极微弱的全局底线微光，增强科技质感
                    let mut base_line: Hsla = rgb(0x56d4dd).into();
                    base_line.a = 0.07;
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox), px(cy - 0.5)), size(px(w), px(1.0))),
                        base_line,
                    ));

                    // 绘制单束带柔光晕与渐隐光刃的流光彗星
                    let mut paint_beam = |center_x: f32,
                                      beam_w: f32,
                                      intensity: f32,
                                      primary_hex: u32,
                                      aura_hex: u32| {
                        if intensity <= 0.01 {
                            return;
                        }
                        let half_w = beam_w * 0.5;
                        if center_x + half_w < ox || center_x - half_w > ox + w {
                            return;
                        }

                        // 多层垂直柔光晕（向标题栏底部与下方内容区柔和扩散）
                        let bloom_layers: [(f32, f32, f32, u32); 4] = [
                            (1.00, 18.0, 0.042, aura_hex),
                            (0.76, 11.0, 0.085, primary_hex),
                            (0.54, 5.4, 0.16, primary_hex),
                            (0.34, 2.6, 0.28, 0x79e8f0),
                        ];
                        for (w_ratio, bh, alpha, hex) in bloom_layers {
                            let lw = beam_w * w_ratio;
                            let mut c: Hsla = rgb(hex).into();
                            c.a = alpha * intensity;
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(px(center_x - lw * 0.5), px(cy - bh * 0.5)),
                                        size(px(lw), px(bh)),
                                    ),
                                    c,
                                )
                                .corner_radii(px(bh * 0.5)),
                            );
                        }

                        // 24 段钟形渐隐激光核心（两端平滑归零，中心极亮白青）
                        let core_w = beam_w * 0.74;
                        let segs = 24usize;
                        let seg_w = core_w / segs as f32;
                        let start_x = center_x - core_w * 0.5;
                        for i in 0..segs {
                            let u = ((i as f32 + 0.5) / segs as f32) * 2.0 - 1.0;
                            let falloff = (1.0 - u * u).max(0.0);
                            let weight = falloff * falloff;
                            if weight <= 0.01 {
                                continue;
                            }
                            let sx = start_x + i as f32 * seg_w;
                            if sx + seg_w < ox || sx > ox + w {
                                continue;
                            }
                            let mut c: Hsla = if weight > 0.62 {
                                rgb(0xe8ffff).into()
                            } else {
                                rgb(primary_hex).into()
                            };
                            c.a = (0.88 * weight * intensity).clamp(0.0, 1.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(sx), px(cy - 0.75)),
                                    size(px(seg_w + 0.6), px(1.5)),
                                ),
                                c,
                            ));
                        }

                        // 中心高光瞬闪点
                        let glint_w = (beam_w * 0.09).clamp(16.0, 32.0);
                        let mut glint: Hsla = rgb(0xffffff).into();
                        glint.a = 0.72 * intensity;
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(center_x - glint_w * 0.5), px(cy - 1.0)),
                                    size(px(glint_w), px(2.0)),
                                ),
                                glint,
                            )
                            .corner_radii(px(1.0)),
                        );
                    };

                    // 主流光束：电光青（#56d4dd + 靛蓝外晕），平稳左→右扫掠
                    let beam1_w = (w * 0.34).clamp(240.0, 440.0);
                    let t1 = (phase * 0.13) % 1.0;
                    let span1 = w + beam1_w * 0.7;
                    let x1 = (ox - beam1_w * 0.35) + t1 * span1;
                    let env1 = (std::f32::consts::PI * t1).sin().powf(0.45);
                    paint_beam(x1, beam1_w, env1, 0x56d4dd, 0x3b82f6);

                    // 次流光束：半周期错位（#39c5cf + 极光紫外晕），保证全程无空窗期
                    let beam2_w = (w * 0.26).clamp(180.0, 340.0);
                    let t2 = (phase * 0.13 + 0.5) % 1.0;
                    let span2 = w + beam2_w * 0.7;
                    let x2 = (ox - beam2_w * 0.35) + t2 * span2;
                    let env2 = (std::f32::consts::PI * t2).sin().powf(0.5) * 0.52;
                    paint_beam(x2, beam2_w, env2, 0x39c5cf, 0x8b5cf6);
                },
            )
            .size_full(),
        )
}
