use crate::state::{ViewportMode, WorkbenchView};
use crate::theme::Palette;
use crate::ui::{dashboard, diff_view, matrix};
use gpui_kit::*;

/// 右侧主视口多模式路由容器（单会话模式全屏铺满终端，与参考图保持一致）。
pub fn render_workspace(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let content: AnyElement = match view.mode {
        ViewportMode::Terminal => render_terminal_stage(view).into_any_element(),
        ViewportMode::Matrix => matrix::render_matrix(view, cx).into_any_element(),
        ViewportMode::FilesDiff => diff_view::render_diff_view(view, cx).into_any_element(),
        ViewportMode::Dashboard => dashboard::render_dashboard(view, cx).into_any_element(),
    };

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(Palette::bg_base())
        .flex()
        .flex_col()
        .child(content)
}

fn render_terminal_stage(view: &WorkbenchView) -> impl IntoElement {
    if let Some(term) = view.active_terminal() {
        div().size_full().child(term).into_any_element()
    } else {
        div()
            .size_full()
            .p_6()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Palette::text_primary())
                    .child("点击左侧项目卡片的 + 或按 ⌘N 启动新终端会话"),
            )
            .into_any_element()
    }
}
