use crate::state::WorkbenchView;
use crate::theme::Palette;
use crate::ui::provider_icon::{render_provider_badge, render_provider_icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use workbench_core::model::AgentKind;

/// 原生 Gemini App 联动协同面板（⌘G 打开，⌘⇧G 一键复制上下文并切换）。
pub fn render_gemini_bridge_modal(
    view: &WorkbenchView,
    cx: &mut Context<WorkbenchView>,
) -> Option<AnyElement> {
    if !view.show_gemini_bridge_modal {
        return None;
    }

    let mut backdrop: Hsla = rgb(0x06080d).into();
    backdrop.a = 0.54;

    let mut subtle_row_sep: Hsla = rgb(0xffffff).into();
    subtle_row_sep.a = 0.06;

    let mut gemini_blue_bg: Hsla = rgb(0x4285f4).into();
    gemini_blue_bg.a = 0.22;
    let mut gemini_blue_hover: Hsla = rgb(0x4285f4).into();
    gemini_blue_hover.a = 0.34;
    let mut gemini_blue_border: Hsla = rgb(0x58a6ff).into();
    gemini_blue_border.a = 0.65;
    let selected = view.gemini_bridge_selected_action;
    let confirm_hint = match selected {
        0 => "复制并切换",
        1 => "仅唤起 Gemini",
        2 => "左右贴边分屏",
        _ => "执行",
    };

    let proj_name = view
        .active_project()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "未选择项目".to_string());
    let branch_text = view
        .active_git_status()
        .map(|st| {
            if st.dirty {
                format!("{} · {} 个变更", st.branch, st.files.len())
            } else {
                format!("{} · clean", st.branch)
            }
        })
        .unwrap_or_else(|| "非 Git 目录".to_string());
    let sess_title = view
        .active_session()
        .map(|s| s.title.clone())
        .unwrap_or_else(|| "无活跃终端会话".to_string());

    let installed = view.gemini_app_installed;
    let opts = view.gemini_handoff_opts;

    Some(
        div()
            .id("gemini-bridge-backdrop")
            .track_focus(&view.modal_focus_handle)
            .key_context("ModalNav")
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
                    .id("gemini-bridge-box")
                    .w(px(420.))
                    .rounded(px(12.))
                    .bg(rgb(0x151926))
                    .border_1()
                    .border_color(Palette::border_subtle())
                    .shadow_xl()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    // 主内容区
                    .child(
                        div()
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            // 顶行：Gemini 徽标 + 标题 + 安装状态 + ESC 键帽
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.))
                                            .child(render_provider_badge(
                                                AgentKind::GeminiCli,
                                                30.,
                                                18.,
                                                8.,
                                                true,
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.))
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(Palette::text_primary())
                                                            .child("Gemini App 联动"),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(5.))
                                                            .text_xs()
                                                            .text_color(if installed {
                                                                Palette::status_running()
                                                            } else {
                                                                Palette::status_badge()
                                                            })
                                                            .child(
                                                                div()
                                                                    .w(px(6.))
                                                                    .h(px(6.))
                                                                    .rounded_full()
                                                                    .bg(if installed {
                                                                        Palette::status_running()
                                                                    } else {
                                                                        Palette::status_badge()
                                                                    }),
                                                            )
                                                            .child(if installed {
                                                                "已检测到原生 Gemini.app"
                                                            } else {
                                                                "未检测到 /Applications/Gemini.app"
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("gemini-bridge-close")
                                            .flex_shrink_0()
                                            .cursor_pointer()
                                            .px(px(6.))
                                            .py(px(2.))
                                            .rounded(px(5.))
                                            .bg(Palette::bg_card())
                                            .border_1()
                                            .border_color(Palette::border_subtle())
                                            .hover(|s| s.bg(Palette::bg_active()))
                                            .text_size(px(10.5))
                                            .text_color(Palette::text_muted())
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.dismiss_modals(cx);
                                            }))
                                            .child("ESC"),
                                    ),
                            )
                            // 当前上下文摘要卡片
                            .child(
                                div()
                                    .px_3()
                                    .py(px(9.))
                                    .rounded(px(9.))
                                    .bg(Palette::bg_card())
                                    .border_1()
                                    .border_color(Palette::border_subtle())
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .text_xs()
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(Palette::text_primary())
                                                    .truncate()
                                                    .child(proj_name),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(6.))
                                                    .py(px(1.))
                                                    .rounded(px(4.))
                                                    .bg(Palette::branch_purple_bg())
                                                    .text_color(Palette::branch_purple())
                                                    .child(format!("⎇ {branch_text}")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(Palette::text_muted())
                                            .truncate()
                                            .child(format!("当前会话：{sess_title}")),
                                    ),
                            )
                            // 上下文打包开关组（macOS Inset Grouped 风格）
                            .child(
                                div()
                                    .rounded(px(10.))
                                    .bg(rgb(0x1d2233))
                                    .border_1()
                                    .border_color(subtle_row_sep)
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(render_toggle_row(
                                        "gemini-opt-git",
                                        "项目路径与 Git 状态",
                                        "包含仓库绝对路径、分支名与变更文件列表",
                                        opts.include_git_summary,
                                        true,
                                        subtle_row_sep,
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_gemini_opt(0, cx);
                                        }),
                                    ))
                                    .child(render_toggle_row(
                                        "gemini-opt-diff",
                                        "变更文件 Diff 摘要",
                                        "附带当前未提交代码的 Unified Diff（自动截断防超长）",
                                        opts.include_diff,
                                        true,
                                        subtle_row_sep,
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_gemini_opt(1, cx);
                                        }),
                                    ))
                                    .child(render_toggle_row(
                                        "gemini-opt-term",
                                        "当前终端最近输出",
                                        "附带活跃终端尾部 40 行日志与报错信息",
                                        opts.include_terminal_tail,
                                        false,
                                        subtle_row_sep,
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_gemini_opt(2, cx);
                                        }),
                                    )),
                            )
                            // 主操作区
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(7.))
                                    // 1. 主按钮：复制上下文并切至 Gemini App
                                    .child(
                                        div()
                                            .id("gemini-action-copy-open")
                                            .w_full()
                                            .h(px(34.))
                                            .px_3()
                                            .cursor_pointer()
                                            .rounded(px(8.))
                                            .bg(if selected == 0 {
                                                gemini_blue_bg
                                            } else {
                                                Palette::bg_card()
                                            })
                                            .border_1()
                                            .border_color(if selected == 0 {
                                                gemini_blue_border
                                            } else {
                                                Palette::border_subtle()
                                            })
                                            .hover(move |s| {
                                                s.bg(if selected == 0 {
                                                    gemini_blue_hover
                                                } else {
                                                    Palette::bg_active()
                                                })
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.copy_context_and_open_gemini(cx);
                                            }))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(7.))
                                                    .child(render_provider_icon(
                                                        AgentKind::GeminiCli,
                                                        14.,
                                                    ))
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(Palette::text_primary())
                                                            .child("复制上下文并切换 Gemini App"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(if selected == 0 {
                                                        Palette::accent_primary()
                                                    } else {
                                                        Palette::text_muted()
                                                    })
                                                    .child("⌘⇧G"),
                                            ),
                                    )
                                    // 2. 次级双按钮：仅唤起 / 左右贴边分屏
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .gap(px(7.))
                                            .child(
                                                div()
                                                    .id("gemini-action-open-only")
                                                    .flex_1()
                                                    .h(px(30.))
                                                    .cursor_pointer()
                                                    .rounded(px(7.))
                                                    .bg(if selected == 1 {
                                                        gemini_blue_bg
                                                    } else {
                                                        Palette::bg_card()
                                                    })
                                                    .border_1()
                                                    .border_color(if selected == 1 {
                                                        gemini_blue_border
                                                    } else {
                                                        Palette::border_subtle()
                                                    })
                                                    .hover(move |s| {
                                                        s.bg(if selected == 1 {
                                                            gemini_blue_hover
                                                        } else {
                                                            Palette::bg_active()
                                                        })
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_xs()
                                                    .font_weight(if selected == 1 {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::MEDIUM
                                                    })
                                                    .text_color(Palette::text_primary())
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.launch_gemini_only(cx);
                                                    }))
                                                    .child("仅唤起 Gemini"),
                                            )
                                            .child(
                                                div()
                                                    .id("gemini-action-snap")
                                                    .flex_1()
                                                    .h(px(30.))
                                                    .cursor_pointer()
                                                    .rounded(px(7.))
                                                    .bg(if selected == 2 {
                                                        gemini_blue_bg
                                                    } else {
                                                        Palette::bg_card()
                                                    })
                                                    .border_1()
                                                    .border_color(if selected == 2 {
                                                        gemini_blue_border
                                                    } else {
                                                        Palette::border_subtle()
                                                    })
                                                    .hover(move |s| {
                                                        s.bg(if selected == 2 {
                                                            gemini_blue_hover
                                                        } else {
                                                            Palette::bg_active()
                                                        })
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .gap(px(5.))
                                                    .text_xs()
                                                    .font_weight(if selected == 2 {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::MEDIUM
                                                    })
                                                    .text_color(Palette::text_primary())
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.snap_gemini_side_by_side(cx);
                                                    }))
                                                    .child("◫")
                                                    .child("左右贴边分屏"),
                                            ),
                                    ),
                            ),
                    )
                    // 底部提示栏
                    .child(
                        div()
                            .px_4()
                            .py(px(9.))
                            .bg(rgb(0x11141f))
                            .border_t_1()
                            .border_color(Palette::border_subtle())
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(11.))
                            .text_color(Palette::text_muted())
                            .child(format!("Tab 切换 · Space/↵ {confirm_hint}"))
                            .child("原生官方 App · 零风控"),
                    ),
            )
            .into_any_element(),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_toggle_row(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    enabled: bool,
    with_bottom_border: bool,
    sep_color: Hsla,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .cursor_pointer()
        .px_3()
        .py(px(8.))
        .when(with_bottom_border, |el| {
            el.border_b_1().border_color(sep_color)
        })
        .hover(|s| s.bg(Palette::bg_card_hover()))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .on_click(on_click)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(Palette::text_primary())
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(Palette::text_muted())
                        .truncate()
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .w(px(32.))
                .h(px(18.))
                .p(px(2.))
                .flex_shrink_0()
                .rounded_full()
                .bg(if enabled {
                    rgb(0x30d158)
                } else {
                    rgb(0x3a4156)
                })
                .flex()
                .items_center()
                .when(enabled, |el| el.justify_end())
                .child(
                    div()
                        .w(px(14.))
                        .h(px(14.))
                        .rounded_full()
                        .bg(rgb(0xffffff))
                        .shadow_sm(),
                ),
        )
}

/// 左下角轻量状态提示条（自动消失，避免被右侧 Gemini 窗口遮挡）。
pub fn render_toast(view: &WorkbenchView) -> Option<AnyElement> {
    let msg = view.toast_message.as_ref()?;
    Some(
        div()
            .absolute()
            .left(px(16.))
            .bottom(px(16.))
            .max_w(px(520.))
            .px_3()
            .py(px(8.))
            .rounded(px(8.))
            .bg(rgb(0x1b2235))
            .border_1()
            .border_color(Palette::border_active())
            .shadow_lg()
            .flex()
            .items_center()
            .gap(px(7.))
            .text_xs()
            .text_color(Palette::text_primary())
            .child(
                div()
                    .w(px(7.))
                    .h(px(7.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(Palette::accent_primary()),
            )
            .child(msg.clone())
            .into_any_element(),
    )
}
