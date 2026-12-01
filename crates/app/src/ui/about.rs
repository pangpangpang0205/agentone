use crate::state::WorkbenchView;
use crate::theme::Palette;
use crate::ui::provider_icon::render_provider_icon;
use gpui_kit::*;
use workbench_core::model::AgentKind;

/// 科技感 About Agentone 弹层（动态星轨网格 + 炫光扫光 + 实时架构与系统遥测卡片 + 支持 Esc 关闭）。
pub fn render_about_modal(
    view: &WorkbenchView,
    cx: &mut Context<WorkbenchView>,
) -> Option<AnyElement> {
    if !view.show_about_modal {
        return None;
    }

    let phase = view.glare_phase;
    let project_count = view.projects.len();
    let session_count = view.sessions.len();
    let running_count = view.running_session_count();
    let latest_sys = view.telemetry.latest().copied();
    let cpu_str = latest_sys
        .map(|s| format!("{:.0}%", s.cpu_percent))
        .unwrap_or_else(|| "--%".to_string());
    let mem_str = latest_sys
        .map(|s| format!("{:.1} GB", s.mem_used_gb))
        .unwrap_or_else(|| "--".to_string());
    let version = format!("v{}-beta", workbench_core::core_version());

    let mut backdrop: Hsla = rgb(0x05070c).into();
    backdrop.a = 0.62;

    let mut glass_border: Hsla = rgb(0xffffff).into();
    glass_border.a = 0.13;

    let mut card_bg: Hsla = rgb(0xffffff).into();
    card_bg.a = 0.04;

    let mut card_border: Hsla = rgb(0xffffff).into();
    card_border.a = 0.08;

    let mut close_bg: Hsla = rgb(0xffffff).into();
    close_bg.a = 0.09;

    let mut close_hover: Hsla = rgb(0xffffff).into();
    close_hover.a = 0.16;

    let agent_chips: Vec<AnyElement> = AgentKind::all()
        .iter()
        .map(|&kind| {
            let adapter = view.agents.get(kind);
            div()
                .px(px(8.))
                .py(px(4.))
                .rounded_full()
                .bg(card_bg)
                .border_1()
                .border_color(card_border)
                .flex()
                .items_center()
                .gap(px(5.))
                .child(render_provider_icon(kind, 13.))
                .child(
                    div()
                        .text_xs()
                        .text_color(Palette::text_primary())
                        .child(adapter.display_name()),
                )
                .into_any_element()
        })
        .collect();

    Some(
        div()
            .id("about-modal-backdrop")
            .track_focus(&view.modal_focus_handle)
            .key_context("Modal")
            .absolute()
            .inset_0()
            .bg(backdrop)
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.dismiss_modals(cx);
            }))
            .child(
                div()
                    .id("about-modal-card")
                    .w(px(468.))
                    .rounded(px(16.))
                    .bg(rgb(0x131724))
                    .border_1()
                    .border_color(glass_border)
                    .shadow_xl()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    // 1. 顶部科技感动态星轨 + 炫光 Hero 舞台
                    .child(
                        div()
                            .relative()
                            .h(px(176.))
                            .w_full()
                            .overflow_hidden()
                            .border_b_1()
                            .border_color(card_border)
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(10.))
                            // 底层 Metal 动态网格 + 轨道 + 炫光扫光
                            .child(render_about_hero_canvas(phase))
                            // 右上角关闭按钮
                            .child(
                                div()
                                    .id("about-close-x")
                                    .cursor_pointer()
                                    .absolute()
                                    .top(px(12.))
                                    .right(px(12.))
                                    .w(px(24.))
                                    .h(px(24.))
                                    .rounded_full()
                                    .bg(close_bg)
                                    .hover(|s| s.bg(close_hover))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(Palette::text_muted())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dismiss_modals(cx);
                                    }))
                                    .child("✕"),
                            )
                            // 中央全息 Squircle 徽标
                            .child(
                                div()
                                    .relative()
                                    .w(px(62.))
                                    .h(px(62.))
                                    .rounded(px(16.))
                                    .bg(linear_gradient(
                                        135.,
                                        linear_color_stop(rgb(0x1e2c4a), 0.0),
                                        linear_color_stop(rgb(0x131828), 1.0),
                                    ))
                                    .border_1()
                                    .border_color(Palette::border_active())
                                    .shadow_lg()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(Palette::accent_primary())
                                            .child("»"),
                                    ),
                            )
                            // 品牌标题与版本胶囊
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(Palette::text_primary())
                                                    .child("Agentone"),
                                            )
                                            .child(
                                                div()
                                                    .px(px(7.))
                                                    .py(px(1.5))
                                                    .rounded_full()
                                                    .bg(Palette::accent_soft_bg())
                                                    .border_1()
                                                    .border_color(Palette::border_active())
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(Palette::accent_primary())
                                                    .child(version),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(Palette::text_muted())
                                            .child("macOS Native Multi-Agent Desktop Workbench"),
                                    ),
                            ),
                    )
                    // 2. 主体架构规格 + 实时遥测矩阵
                    .child(
                        div()
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_3()
                            // 2x2 科技规格卡片
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(render_spec_card(
                                                "RENDER ENGINE",
                                                "Rust + GPUI",
                                                "Metal GPU · 60fps 合帧",
                                                Palette::accent_primary(),
                                                card_bg,
                                                card_border,
                                            ))
                                            .child(render_spec_card(
                                                "TERMINAL CORE",
                                                "Native PTY",
                                                "CoreText · 中文 IME · 24-bit",
                                                Palette::speed_cyan(),
                                                card_bg,
                                                card_border,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(render_spec_card(
                                                "WORKSPACE LIVE",
                                                &format!("{project_count} 项目 · {session_count} 会话"),
                                                &format!("{running_count} 运行中 · Worktree 隔离"),
                                                Palette::status_running(),
                                                card_bg,
                                                card_border,
                                            ))
                                            .child(render_spec_card(
                                                "HOST TELEMETRY",
                                                &format!("CPU {cpu_str} · {mem_str}"),
                                                "纯只读采样 · 零主线程阻塞",
                                                Palette::branch_purple(),
                                                card_bg,
                                                card_border,
                                            )),
                                    ),
                            )
                            // 支持的 Agent 矩阵
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(Palette::text_muted())
                                            .child("INTEGRATED AGENTS"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(6.))
                                            .children(agent_chips),
                                    ),
                            ),
                    )
                    // 3. 底部签注与关闭栏
                    .child(
                        div()
                            .px_4()
                            .py(px(11.))
                            .bg(rgb(0x0f131f))
                            .border_t_1()
                            .border_color(card_border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(Palette::text_muted())
                                    .child("Zero-Invasive CLI · Built for macOS Apple Silicon"),
                            )
                            .child(
                                div()
                                    .id("about-close-btn")
                                    .cursor_pointer()
                                    .px_3()
                                    .py(px(5.))
                                    .rounded(px(7.))
                                    .bg(close_bg)
                                    .border_1()
                                    .border_color(card_border)
                                    .hover(|s| s.bg(close_hover))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Palette::text_primary())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dismiss_modals(cx);
                                    }))
                                    .child("完成"),
                            ),
                    ),
            )
            .into_any_element(),
    )
}

fn render_spec_card(
    kicker: &'static str,
    value: &str,
    sub: &str,
    accent: Hsla,
    bg: Hsla,
    border: Hsla,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .px_3()
        .py(px(10.))
        .rounded(px(10.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(div().w(px(5.)).h(px(5.)).rounded_full().bg(accent))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(Palette::text_muted())
                        .child(kicker),
                ),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Palette::text_primary())
                .truncate()
                .child(value.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(Palette::text_muted())
                .truncate()
                .child(sub.to_string()),
        )
}

/// About 顶部科技感舞台：点阵网格 + 同心轨道环 + 旋转粒子 + 动态炫光扫光。
fn render_about_hero_canvas(phase: f32) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| phase,
        move |bounds, phase, window, _cx| {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.42;

            // 1. 细腻科技网格线
            let mut grid_color: Hsla = rgb(0x58a6ff).into();
            grid_color.a = 0.055;
            let spacing = 26.0;
            let mut gx = ox + spacing * 0.5;
            while gx < ox + w {
                let mut line = PathBuilder::stroke(px(1.));
                line.move_to(point(px(gx), px(oy)));
                line.line_to(point(px(gx), px(oy + h)));
                if let Ok(path) = line.build() {
                    window.paint_path(path, grid_color);
                }
                gx += spacing;
            }
            let mut gy = oy + spacing * 0.5;
            while gy < oy + h {
                let mut line = PathBuilder::stroke(px(1.));
                line.move_to(point(px(ox), px(gy)));
                line.line_to(point(px(ox + w), px(gy)));
                if let Ok(path) = line.build() {
                    window.paint_path(path, grid_color);
                }
                gy += spacing;
            }

            // 2. 漂浮极光光斑（蓝 / 紫 / 青三层柔和叠光）
            let orbs = [
                (
                    cx + (phase * 0.65).cos() * 96.0,
                    cy + (phase * 0.45).sin() * 26.0,
                    92.0,
                    rgb(0x58a6ff),
                    0.12_f32,
                ),
                (
                    cx - (phase * 0.52).cos() * 105.0,
                    cy - (phase * 0.62).sin() * 22.0,
                    86.0,
                    rgb(0xa371f7),
                    0.11_f32,
                ),
                (
                    cx + (phase * 0.85).sin() * 58.0,
                    cy + 14.0,
                    68.0,
                    rgb(0x39c5cf),
                    0.09_f32,
                ),
            ];
            for (px_c, py_c, radius, base_rgb, peak_alpha) in orbs {
                for layer in 0..3 {
                    let scale = 1.0 - layer as f32 * 0.28;
                    let r = radius * scale;
                    let mut col: Hsla = base_rgb.into();
                    col.a = peak_alpha * (0.55 + layer as f32 * 0.25);
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(px(px_c - r), px(py_c - r * 0.65)),
                                size(px(r * 2.0), px(r * 1.3)),
                            ),
                            col,
                        )
                        .corner_radii(px(r)),
                    );
                }
            }

            // 3. 同心科技轨道环 + 旋转发光节点
            for (idx, radius) in [56.0_f32, 92.0, 134.0].iter().enumerate() {
                let mut ring_col: Hsla = if idx == 1 {
                    rgb(0xa371f7).into()
                } else {
                    rgb(0x58a6ff).into()
                };
                ring_col.a = 0.18 - idx as f32 * 0.04;
                let mut ring = PathBuilder::stroke(px(1.));
                let segs = 48usize;
                for i in 0..=segs {
                    let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                    let pt = point(px(cx + radius * a.cos()), px(cy + radius * 0.56 * a.sin()));
                    if i == 0 {
                        ring.move_to(pt);
                    } else {
                        ring.line_to(pt);
                    }
                }
                if let Ok(path) = ring.build() {
                    window.paint_path(path, ring_col);
                }

                // 轨道卫星光点
                let dir = if idx % 2 == 0 { 1.0 } else { -1.0 };
                let angle = phase * (0.9 - idx as f32 * 0.22) * dir + idx as f32 * 2.1;
                let sx = cx + radius * angle.cos();
                let sy = cy + radius * 0.56 * angle.sin();
                let mut sat_glow: Hsla = if idx == 1 {
                    rgb(0x39c5cf).into()
                } else {
                    rgb(0x58a6ff).into()
                };
                sat_glow.a = 0.35;
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(sx - 5.0), px(sy - 5.0)), size(px(10.0), px(10.0))),
                        sat_glow,
                    )
                    .corner_radii(px(5.0)),
                );
                let mut sat_core: Hsla = rgb(0xffffff).into();
                sat_core.a = 0.85;
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(sx - 2.0), px(sy - 2.0)), size(px(4.0), px(4.0))),
                        sat_core,
                    )
                    .corner_radii(px(2.0)),
                );
            }

            // 4. 斜向全息炫光扫光束
            let sweep_cycle = (phase * 0.42) % 2.6;
            if sweep_cycle < 1.35 {
                let t = sweep_cycle / 1.35;
                let beam_x = ox - 110.0 + t * (w + 220.0);
                let mut beam_outer: Hsla = rgb(0x7cc4ff).into();
                beam_outer.a = 0.08 * (std::f32::consts::PI * t).sin();
                let mut outer = PathBuilder::fill();
                outer.move_to(point(px(beam_x - 36.0), px(oy)));
                outer.line_to(point(px(beam_x + 36.0), px(oy)));
                outer.line_to(point(px(beam_x - 4.0), px(oy + h)));
                outer.line_to(point(px(beam_x - 76.0), px(oy + h)));
                outer.close();
                if let Ok(path) = outer.build() {
                    window.paint_path(path, beam_outer);
                }

                let mut beam_core: Hsla = rgb(0xffffff).into();
                beam_core.a = 0.14 * (std::f32::consts::PI * t).sin();
                let mut core = PathBuilder::fill();
                core.move_to(point(px(beam_x - 8.0), px(oy)));
                core.line_to(point(px(beam_x + 8.0), px(oy)));
                core.line_to(point(px(beam_x - 32.0), px(oy + h)));
                core.line_to(point(px(beam_x - 48.0), px(oy + h)));
                core.close();
                if let Ok(path) = core.build() {
                    window.paint_path(path, beam_core);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
