use crate::state::{DiffDisplayMode, WorkbenchView};
use crate::theme::Palette;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

/// Files & Diff 实时代码审阅视图（支持 Unified / Split 切换，由 gix + similar 驱动）。
pub fn render_diff_view(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let project_name = view
        .active_project()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "未选择项目".to_string());

    let git_status = view.active_git_status();
    let files = git_status.map(|s| s.files.as_slice()).unwrap_or(&[]);
    let total_add = git_status.map(|s| s.total_added).unwrap_or(0);
    let total_del = git_status.map(|s| s.total_deleted).unwrap_or(0);

    let selected_idx = view
        .selected_diff_file_idx
        .min(files.len().saturating_sub(1));
    let active_file = files.get(selected_idx);

    let file_items: Vec<AnyElement> = files
        .iter()
        .enumerate()
        .map(|(idx, f)| {
            let is_sel = idx == selected_idx;
            div()
                .id(SharedString::from(format!("diff-file-{idx}")))
                .cursor_pointer()
                .px_2()
                .py(px(6.))
                .rounded(px(6.))
                .bg(if is_sel {
                    Palette::bg_active()
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| s.bg(Palette::bg_card_hover()))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_xs()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_diff_file_idx = idx;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            div()
                                .text_color(Palette::status_badge())
                                .font_weight(FontWeight::BOLD)
                                .child(f.kind.short_code()),
                        )
                        .child(
                            div()
                                .text_color(Palette::text_primary())
                                .truncate()
                                .child(f.path.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_color(Palette::status_running())
                                .child(format!("+{}", f.added)),
                        )
                        .child(
                            div()
                                .text_color(Palette::status_deleted())
                                .child(format!("-{}", f.deleted)),
                        ),
                )
                .into_any_element()
        })
        .collect();

    let diff_rows: Vec<AnyElement> = active_file
        .map(|f| match view.diff_mode {
            DiffDisplayMode::Unified => render_unified_lines(&f.unified_diff),
            DiffDisplayMode::Split => render_split_lines(&f.unified_diff),
        })
        .unwrap_or_default();

    let is_unified = view.diff_mode == DiffDisplayMode::Unified;

    div()
        .size_full()
        .flex()
        .flex_col()
        // 顶栏（含 Unified / Split 分段切换）
        .child(
            div()
                .h(px(36.))
                .px_4()
                .border_b_1()
                .border_color(Palette::border_subtle())
                .bg(Palette::bg_sidebar())
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .child(format!("{project_name} · Files & Diff")),
                        )
                        .child(
                            div()
                                .text_color(Palette::status_running())
                                .child(format!("+{total_add}")),
                        )
                        .child(
                            div()
                                .text_color(Palette::status_deleted())
                                .child(format!("-{total_del}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .p(px(2.))
                                .rounded(px(6.))
                                .bg(Palette::bg_base())
                                .border_1()
                                .border_color(Palette::border_subtle())
                                .flex()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .id("diff-mode-unified")
                                        .cursor_pointer()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .bg(if is_unified {
                                            Palette::bg_active()
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .text_color(if is_unified {
                                            Palette::text_primary()
                                        } else {
                                            Palette::text_muted()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_diff_mode(DiffDisplayMode::Unified, cx);
                                        }))
                                        .child("Unified"),
                                )
                                .child(
                                    div()
                                        .id("diff-mode-split")
                                        .cursor_pointer()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .bg(if !is_unified {
                                            Palette::bg_active()
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .text_color(if !is_unified {
                                            Palette::text_primary()
                                        } else {
                                            Palette::text_muted()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_diff_mode(DiffDisplayMode::Split, cx);
                                        }))
                                        .child("Split"),
                                ),
                        )
                        .child(
                            div()
                                .text_color(Palette::text_muted())
                                .child(format!("{} files · ⌘O", files.len())),
                        ),
                ),
        )
        // 主体：左文件列表 + 右代码 Diff
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(
                    div()
                        .id("diff-files-scroll")
                        .w(px(260.))
                        .h_full()
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .border_r_1()
                        .border_color(Palette::border_subtle())
                        .bg(Palette::bg_sidebar())
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(file_items)
                        .when(files.is_empty(), |el| {
                            el.child(
                                div()
                                    .p_3()
                                    .text_xs()
                                    .text_color(Palette::text_muted())
                                    .child("工作区干净，暂无未提交变更"),
                            )
                        }),
                )
                .child(
                    div()
                        .id("diff-code-scroll")
                        .flex_1()
                        .h_full()
                        .overflow_y_scroll()
                        .bg(Palette::bg_base())
                        .py_2()
                        .flex()
                        .flex_col()
                        .children(diff_rows)
                        .when(active_file.is_none(), |el| {
                            el.child(
                                div()
                                    .p_6()
                                    .text_xs()
                                    .text_color(Palette::text_muted())
                                    .child("在仓库中修改任意文件，左侧 +新增 -删除 将在 1 秒内自动刷新。"),
                            )
                        }),
                ),
        )
}

fn render_unified_lines(unified: &str) -> Vec<AnyElement> {
    unified
        .lines()
        .take(500)
        .enumerate()
        .map(|(idx, line)| {
            let (bg, fg) = if line.starts_with("@@") {
                (Palette::diff_hunk_bg(), Palette::accent_primary())
            } else if line.starts_with('+') && !line.starts_with("+++") {
                (Palette::diff_add_bg(), Palette::status_running())
            } else if line.starts_with('-') && !line.starts_with("---") {
                (Palette::diff_del_bg(), Palette::status_deleted())
            } else {
                (gpui_kit::transparent_black(), Palette::text_primary())
            };
            div()
                .w_full()
                .flex()
                .bg(bg)
                .text_xs()
                .child(
                    div()
                        .w(px(44.))
                        .flex_shrink_0()
                        .px_2()
                        .py(px(1.))
                        .text_color(Palette::text_muted())
                        .border_r_1()
                        .border_color(Palette::border_subtle())
                        .child(format!("{}", idx + 1)),
                )
                .child(
                    div()
                        .flex_1()
                        .px_3()
                        .py(px(1.))
                        .text_color(fg)
                        .child(line.to_string()),
                )
                .into_any_element()
        })
        .collect()
}

fn render_split_lines(unified: &str) -> Vec<AnyElement> {
    unified
        .lines()
        .take(500)
        .map(|line| {
            if line.starts_with("@@") || line.starts_with("---") || line.starts_with("+++") {
                return div()
                    .w_full()
                    .px_3()
                    .py(px(2.))
                    .bg(Palette::diff_hunk_bg())
                    .text_xs()
                    .text_color(Palette::accent_primary())
                    .child(line.to_string())
                    .into_any_element();
            }

            let is_del = line.starts_with('-');
            let is_add = line.starts_with('+');
            let left_bg = if is_del {
                Palette::diff_del_bg()
            } else {
                gpui_kit::transparent_black()
            };
            let right_bg = if is_add {
                Palette::diff_add_bg()
            } else {
                gpui_kit::transparent_black()
            };
            let left_text = if is_add { "" } else { line };
            let right_text = if is_del { "" } else { line };

            div()
                .w_full()
                .flex()
                .text_xs()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px_3()
                        .py(px(1.))
                        .bg(left_bg)
                        .border_r_1()
                        .border_color(Palette::border_subtle())
                        .text_color(if is_del {
                            Palette::status_deleted()
                        } else {
                            Palette::text_primary()
                        })
                        .truncate()
                        .child(left_text.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px_3()
                        .py(px(1.))
                        .bg(right_bg)
                        .text_color(if is_add {
                            Palette::status_running()
                        } else {
                            Palette::text_primary()
                        })
                        .truncate()
                        .child(right_text.to_string()),
                )
                .into_any_element()
        })
        .collect()
}
