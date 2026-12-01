use crate::state::{ViewportMode, WorkbenchView};
use crate::theme::Palette;
use crate::ui::provider_icon::render_provider_icon;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use workbench_core::model::{AgentKind, SessionStatus};

/// 顶部一体化标题栏（高度 38px：左 `branch*` + 中一体化遥测胶囊 + 右 CPU Sparkline / MEM / 图标）。
pub fn render_titlebar(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let (branch_name, dirty) = view
        .active_git_status()
        .map(|st| (st.branch.clone(), st.dirty))
        .unwrap_or_else(|| ("--".to_string(), false));

    let active_sess = view.active_session();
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
                // 左侧区：`⎇ main *`
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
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
                                }),
                        ),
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
                        .child(
                            div()
                                .id("tb-toggle-sidebar")
                                .cursor_pointer()
                                .w(px(24.))
                                .h(px(24.))
                                .rounded(px(5.))
                                .bg(if is_sidebar_open {
                                    Palette::bg_active()
                                } else {
                                    gpui_kit::transparent_black()
                                })
                                .hover(|s| s.bg(Palette::bg_card()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(if is_sidebar_open {
                                    Palette::accent_primary()
                                } else {
                                    Palette::text_muted()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_sidebar(cx);
                                }))
                                .child("◧"),
                        ),
                ),
        )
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
