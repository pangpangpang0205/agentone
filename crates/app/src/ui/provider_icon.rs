use crate::assets::{PATH_ANTIGRAVITY, PATH_CLAUDE, PATH_GEMINI, PATH_OPENAI};
use gpui_kit::*;
use workbench_core::model::AgentKind;

pub fn provider_icon_path(kind: AgentKind) -> Option<&'static str> {
    match kind {
        AgentKind::Antigravity => Some(PATH_ANTIGRAVITY),
        AgentKind::ClaudeCode => Some(PATH_CLAUDE),
        AgentKind::Codex => Some(PATH_OPENAI),
        AgentKind::GeminiCli => Some(PATH_GEMINI),
        AgentKind::Terminal => None,
    }
}

pub fn provider_accent(kind: AgentKind) -> Hsla {
    match kind {
        AgentKind::Antigravity => rgb(0x58a6ff).into(),
        AgentKind::ClaudeCode => rgb(0xd97757).into(),
        AgentKind::Codex => rgb(0xe6edf3).into(),
        AgentKind::GeminiCli => rgb(0x4285f4).into(),
        AgentKind::Terminal => rgb(0x8b94a8).into(),
    }
}

/// 纯官方图标（无外框），适用于标题栏胶囊、About 标签等紧凑区域。
pub fn render_provider_icon(kind: AgentKind, size_px: f32) -> AnyElement {
    if let Some(path) = provider_icon_path(kind) {
        img(path)
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else {
        div()
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px((size_px * 0.72).max(9.)))
            .font_weight(FontWeight::BOLD)
            .text_color(provider_accent(kind))
            .child(">_")
            .into_any_element()
    }
}

/// 带深色圆角容器的官方图标徽标，适用于侧边栏会话列表、Agent 选择器与确认弹窗。
pub fn render_provider_badge(
    kind: AgentKind,
    box_px: f32,
    icon_px: f32,
    radius_px: f32,
    active: bool,
) -> AnyElement {
    let mut box_bg: Hsla = rgb(0xffffff).into();
    box_bg.a = if active { 0.08 } else { 0.045 };

    let mut box_border: Hsla = if active {
        rgb(0x5ec7d4).into()
    } else {
        rgb(0xffffff).into()
    };
    box_border.a = if active { 0.45 } else { 0.12 };

    div()
        .w(px(box_px))
        .h(px(box_px))
        .flex_shrink_0()
        .rounded(px(radius_px))
        .bg(box_bg)
        .border_1()
        .border_color(box_border)
        .flex()
        .items_center()
        .justify_center()
        .child(render_provider_icon(kind, icon_px))
        .into_any_element()
}
