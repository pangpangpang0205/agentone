use crate::state::WorkbenchView;
use crate::theme::Palette;
use gpui_kit::*;
use workbench_core::model::SessionStatus;

/// Dashboard 遥测统计大盘（实时 60s CPU/MEM 双曲线 + 项目活跃度 + 会话遥测表）。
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

    let cpu_series: Vec<f32> = view
        .telemetry
        .samples()
        .iter()
        .map(|s| s.cpu_percent)
        .collect();
    let mem_series: Vec<f32> = view
        .telemetry
        .samples()
        .iter()
        .map(|s| ((s.mem_used_gb / s.mem_total_gb.max(1.0)) * 100.0) as f32)
        .collect();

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
                                .child(s.model.clone().unwrap_or_else(|| s.agent.display_name().to_string())),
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
        .child(
            div()
                .p_4()
                .rounded(px(8.))
                .bg(Palette::bg_card())
                .border_1()
                .border_color(Palette::border_subtle())
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .child("系统负载 60 秒实时双曲线（CPU 蓝 / MEM 绿）"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child(format!("已采样 {} / 60 点", view.telemetry.len())),
                        ),
                )
                .child(render_dual_chart(cpu_series, mem_series, px(760.), px(130.))),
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

fn render_dual_chart(
    cpu: Vec<f32>,
    mem: Vec<f32>,
    width: Pixels,
    height: Pixels,
) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (cpu.clone(), mem.clone()),
        move |bounds, (cpu_pts, mem_pts), window, _cx| {
            let draw_line = |pts: &[f32], color: Hsla, window: &mut Window| {
                if pts.len() < 2 {
                    return;
                }
                let mut builder = PathBuilder::stroke(px(1.6));
                let w: f32 = bounds.size.width.into();
                let h: f32 = bounds.size.height.into();
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();
                let n = pts.len();
                for (i, &val) in pts.iter().enumerate() {
                    let x = ox + (i as f32 / (n - 1) as f32) * w;
                    let y = oy + h - (val.clamp(0.0, 100.0) / 100.0) * (h - 6.0) - 3.0;
                    if i == 0 {
                        builder.move_to(point(px(x), px(y)));
                    } else {
                        builder.line_to(point(px(x), px(y)));
                    }
                }
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            };
            draw_line(&mem_pts, Palette::status_running(), window);
            draw_line(&cpu_pts, Palette::accent_primary(), window);
        },
    )
    .w(width)
    .h(height)
}

fn kpi_card(title: &'static str, value: String, subtitle: &'static str) -> impl IntoElement {
    div()
        .flex_1()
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
                .child(value),
        )
        .child(
            div()
                .text_xs()
                .text_color(Palette::text_muted())
                .child(subtitle),
        )
}
