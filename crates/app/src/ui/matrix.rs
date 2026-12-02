use crate::state::WorkbenchView;
use crate::theme::Palette;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use workbench_core::model::SessionStatus;

/// Matrix 多终端分屏矩阵视图（并行渲染多个实时 TerminalView，非聚焦格自动降频）。
pub fn render_matrix(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let cols = view.matrix_cols.clamp(2, 3);
    let limit = cols * 2;
    let active_sid = view.active_session_id.as_deref();

    let cards: Vec<AnyElement> = view
        .sessions
        .iter()
        .take(limit)
        .map(|s| {
            let sid_focus = s.id.clone();
            let sid_expand = s.id.clone();
            let is_focused = active_sid == Some(s.id.as_str());
            let has_unread = view.unread_sessions.contains(&s.id);
            let status_color = match s.status {
                SessionStatus::Running => Palette::status_running(),
                SessionStatus::Ready => Palette::status_ready(),
                SessionStatus::NeedsAttention => Palette::status_badge(),
                SessionStatus::Exited => Palette::status_deleted(),
            };
            let proj_name = if s.ephemeral {
                "临时沙盒"
            } else {
                view.projects
                    .iter()
                    .find(|p| p.id == s.project_id)
                    .map(|p| p.name.as_str())
                    .unwrap_or("")
            };

            let body: AnyElement = if let Some(term) = view.terminals.get(&s.id).cloned() {
                div().flex_1().min_h_0().size_full().child(term).into_any_element()
            } else {
                div()
                    .flex_1()
                    .p_3()
                    .text_xs()
                    .text_color(Palette::text_muted())
                    .child("点击激活终端...")
                    .into_any_element()
            };

            div()
                .id(SharedString::from(format!("matrix-cell-{}", s.id)))
                .min_h(px(220.))
                .rounded(px(8.))
                .bg(Palette::bg_sidebar())
                .border_1()
                .border_color(if is_focused {
                    Palette::accent_primary()
                } else {
                    Palette::border_subtle()
                })
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.focus_matrix_session(&sid_focus, cx);
                    }),
                )
                .child(
                    div()
                        .h(px(28.))
                        .px_2()
                        .border_b_1()
                        .border_color(Palette::border_subtle())
                        .bg(if is_focused {
                            Palette::bg_active()
                        } else {
                            Palette::bg_card()
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w_0()
                                .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(if has_unread {
                                    Palette::status_deleted()
                                } else {
                                    status_color
                                }))
                                .child(
                                    div()
                                        .text_color(Palette::text_primary())
                                        .font_weight(FontWeight::MEDIUM)
                                        .truncate()
                                        .child(s.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(Palette::text_muted())
                                        .child(proj_name.to_string()),
                                )
                                .when(s.ephemeral, |el| {
                                    el.child(
                                        div()
                                            .px(px(4.))
                                            .rounded(px(3.))
                                            .bg(Palette::badge_soft_bg())
                                            .text_color(Palette::token_amber())
                                            .child("TMP"),
                                    )
                                })
                                .when(s.worktree_path.is_some(), |el| {
                                    el.child(
                                        div()
                                            .px(px(4.))
                                            .rounded(px(3.))
                                            .bg(Palette::accent_soft_bg())
                                            .text_color(rgb(0x56d4dd))
                                            .child("WT"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_color(Palette::text_muted())
                                        .child(if is_focused { "60fps" } else { "降频" }),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("matrix-exp-{}", s.id)))
                                        .cursor_pointer()
                                        .px(px(5.))
                                        .rounded(px(4.))
                                        .bg(Palette::bg_base())
                                        .border_1()
                                        .border_color(Palette::border_subtle())
                                        .text_color(Palette::accent_primary())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.select_session(&sid_expand, cx);
                                        }))
                                        .child("全屏"),
                                ),
                        ),
                )
                .child(body)
                .into_any_element()
        })
        .collect();

    div()
        .size_full()
        .p_3()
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
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .child("Matrix · 多终端并行矩阵"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child("单击聚焦交互 · 非聚焦格自动降频"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .p(px(2.))
                                .rounded(px(6.))
                                .bg(Palette::bg_sidebar())
                                .border_1()
                                .border_color(Palette::border_subtle())
                                .flex()
                                .gap(px(2.))
                                .text_xs()
                                .child(
                                    div()
                                        .id("matrix-2x2")
                                        .cursor_pointer()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .bg(if cols == 2 {
                                            Palette::bg_active()
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .text_color(if cols == 2 {
                                            Palette::text_primary()
                                        } else {
                                            Palette::text_muted()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_matrix_cols(2, cx);
                                        }))
                                        .child("2 × 2"),
                                )
                                .child(
                                    div()
                                        .id("matrix-3x2")
                                        .cursor_pointer()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .bg(if cols == 3 {
                                            Palette::bg_active()
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .text_color(if cols == 3 {
                                            Palette::text_primary()
                                        } else {
                                            Palette::text_muted()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_matrix_cols(3, cx);
                                        }))
                                        .child("3 × 2"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child("⌘M 返回"),
                        ),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .grid()
                .when(cols == 2, |el| el.grid_cols(2))
                .when(cols == 3, |el| el.grid_cols(3))
                .gap_3()
                .children(cards)
                .when(view.sessions.is_empty(), |el| {
                    el.child(
                        div()
                            .p_4()
                            .rounded(px(8.))
                            .bg(Palette::bg_card())
                            .border_1()
                            .border_color(Palette::border_subtle())
                            .text_xs()
                            .text_color(Palette::text_muted())
                            .child("暂无会话，按 ⌘N 创建会话后即可在 Matrix 中并行监控"),
                    )
                }),
        )
}
