use crate::state::{AgentPickerTarget, ViewportMode, WorkbenchView, format_relative_time};
use crate::theme::Palette;
use crate::ui::provider_icon::{render_provider_badge, render_provider_icon};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use workbench_core::model::{AgentKind, Project, Session, SessionStatus};

/// 左侧边栏（默认 272px，复刻参考图：居中 One 品牌区、Dashboard/Matrix 切换、项目卡片与树形 L 连接线）。
pub fn render_sidebar(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> impl IntoElement {
    let total_projects = view.projects.len();
    let total_sessions = view.sessions.len();
    let running_count = view.running_session_count();
    let is_dashboard = view.mode == ViewportMode::Dashboard;
    let is_matrix = view.mode == ViewportMode::Matrix;
    let has_drag = cx.has_active_drag();
    let active_project_slot = if has_drag {
        view.project_drop_slot
    } else {
        None
    };
    let active_session_slot = if has_drag {
        view.session_drop_slot.clone()
    } else {
        None
    };

    let mut project_items: Vec<AnyElement> = Vec::with_capacity(total_projects * 2 + 1);
    if total_projects > 0 {
        project_items.push(render_project_drop_slot(
            0,
            active_project_slot == Some(0),
            14.,
            cx,
        ));
        for (idx, proj) in view.projects.iter().enumerate() {
            project_items.push(
                render_project_card(view, proj, idx, active_session_slot.as_ref(), cx)
                    .into_any_element(),
            );
            project_items.push(render_project_drop_slot(
                idx + 1,
                active_project_slot == Some(idx + 1),
                14.,
                cx,
            ));
        }
    }

    div()
        .w(px(view.sidebar_width))
        .h_full()
        .flex_shrink_0()
        .overflow_hidden()
        .bg(Palette::bg_sidebar())
        .border_r_1()
        .border_color(Palette::border_subtle())
        .flex()
        .flex_col()
        // 1. 顶部居中品牌区（独立局部重绘实体，点击打开科技感 About 页）
        .child(view.brand_glare.clone())
        // 2. 快捷视图切换行（Dashboard / Matrix N · ⌘M）
        .child(
            div()
                .px(px(10.))
                .pt_3()
                .pb_2()
                .flex()
                .gap(px(6.))
                .child(
                    div()
                        .id("nav-dashboard")
                        .flex_1()
                        .cursor_pointer()
                        .px(px(9.))
                        .py(px(7.))
                        .rounded(px(7.))
                        .bg(if is_dashboard {
                            Palette::bg_active()
                        } else {
                            Palette::bg_card()
                        })
                        .border_1()
                        .border_color(if is_dashboard {
                            Palette::border_active()
                        } else {
                            Palette::border_subtle()
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mode(ViewportMode::Dashboard, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .text_color(Palette::text_primary())
                                .font_weight(FontWeight::MEDIUM)
                                .child("⊞")
                                .child("Dashboard"),
                        ),
                )
                .child(
                    div()
                        .id("nav-matrix")
                        .flex_1()
                        .cursor_pointer()
                        .px(px(9.))
                        .py(px(7.))
                        .rounded(px(7.))
                        .bg(if is_matrix {
                            Palette::bg_active()
                        } else {
                            Palette::bg_card()
                        })
                        .border_1()
                        .border_color(if is_matrix {
                            Palette::border_active()
                        } else {
                            Palette::border_subtle()
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mode(ViewportMode::Matrix, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .text_color(Palette::text_primary())
                                .font_weight(FontWeight::MEDIUM)
                                .child("◫")
                                .child("Matrix"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_color(Palette::text_muted())
                                        .child(format!("{total_sessions}")),
                                )
                                .child(div().text_color(Palette::text_muted()).child("⌘M")),
                        ),
                ),
        )
        // 3. 统计标题行（当前项目 N / M 会话 +）
        .child(
            div()
                .px_3()
                .py(px(7.))
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(Palette::text_muted())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child("当前项目")
                        .child(
                            div()
                                .px(px(5.))
                                .rounded(px(4.))
                                .bg(Palette::bg_card())
                                .border_1()
                                .border_color(Palette::border_subtle())
                                .text_color(Palette::text_primary())
                                .child(format!("{total_projects}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(format!("{total_sessions} 会话"))
                        .child(
                            div()
                                .id("btn-add-project")
                                .cursor_pointer()
                                .w(px(20.))
                                .h(px(20.))
                                .rounded(px(5.))
                                .bg(Palette::bg_card())
                                .border_1()
                                .border_color(Palette::border_subtle())
                                .hover(|s| s.bg(Palette::bg_active()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(Palette::text_primary())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_add_project_dialog(cx);
                                }))
                                .child("+"),
                        ),
                ),
        )
        // 4. 可滚动项目卡片列表（间隔处内置 14px 拖拽插入槽位，悬停时在间隔处亮起光条）
        .child(
            div()
                .id("projects-scroll")
                .flex_1()
                .overflow_y_scroll()
                .px(px(10.))
                .pt(px(2.))
                .pb_4()
                .flex()
                .flex_col()
                .on_drag_move::<DragProject>(cx.listener(|this, event: &DragMoveEvent<DragProject>, _, cx| {
                    if !event.bounds.contains(&event.event.position) {
                        this.set_project_drop_slot(None, cx);
                    }
                }))
                .on_drag_move::<DragSession>(cx.listener(|this, event: &DragMoveEvent<DragSession>, _, cx| {
                    if !event.bounds.contains(&event.event.position) {
                        this.set_session_drop_slot(None, cx);
                    }
                }))
                .child(render_ephemeral_card(view, active_session_slot.as_ref(), cx))
                .children(project_items)
                .when(total_projects == 0, |el| {
                    el.child(
                        div()
                            .mt(px(14.))
                            .p_3()
                            .rounded(px(12.))
                            .bg(Palette::project_card_bg())
                            .border_1()
                            .border_color(Palette::project_card_border())
                            .text_xs()
                            .text_color(Palette::text_muted())
                            .child("点击右上角 + 添加本地 Git 项目目录"),
                    )
                }),
        )
        // 5. 底部状态条（● N 运行中 + 右下角图标）
        .child(
            div()
                .h(px(32.))
                .px_3()
                .border_t_1()
                .border_color(Palette::border_subtle())
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(Palette::text_muted())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .w(px(6.))
                                .h(px(6.))
                                .rounded_full()
                                .bg(if running_count > 0 {
                                    Palette::status_running()
                                } else {
                                    Palette::text_muted()
                                }),
                        )
                        .child(format!("{running_count} 运行中")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child("⌘")
                        .child("◧"),
                ),
        )
}

/// 独立的左上角品牌炫光实体：仅自身局部重绘，不触发根视图重建；窗口失焦时自动暂停。
pub struct BrandGlareView {
    phase: f32,
    window_active: Arc<AtomicBool>,
    parent: WeakEntity<WorkbenchView>,
}

impl BrandGlareView {
    pub fn new(parent: WeakEntity<WorkbenchView>, cx: &mut Context<Self>) -> Self {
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
            parent,
        }
    }
}

impl Render for BrandGlareView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window_active
            .store(window.is_window_active(), Ordering::Relaxed);
        render_brand_glare_header(self.phase, cx)
    }
}

/// 左上角动态炫光品牌区（极光流光 + 斜向高光扫光 + 底边呼吸光脉，点击打开科技感 About 页）。
fn render_brand_glare_header(
    phase: f32,
    cx: &mut Context<BrandGlareView>,
) -> impl IntoElement {
    // 随相位轻微呼吸的 `»` 标志亮色
    let pulse = (phase * 1.1).sin() * 0.5 + 0.5;
    let mut chevron_color: Hsla = rgb(0x58a6ff).into();
    chevron_color.l = 0.62 + pulse * 0.14;

    div()
        .id("brand-about-trigger")
        .relative()
        .w_full()
        .h(px(74.))
        .overflow_hidden()
        .cursor_pointer()
        .border_b_1()
        .border_color(Palette::border_subtle())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.))
        .on_click(cx.listener(|this, _, _, cx| {
            let _ = this.parent.update(cx, |view, cx| {
                view.open_about_modal(cx);
            });
        }))
        // 底层动态炫光 Canvas（Metal GPU 绘制）
        .child(
            canvas(
                move |_bounds, _window, _cx| phase,
                move |bounds, phase, window, _cx| {
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    let cx = ox + w * 0.5;
                    let cy = oy + h * 0.5;

                    // 1. 漂浮双色极光光晕（青蓝 + 紫罗兰柔和交错流动）
                    let x1 = cx + (phase * 0.72).cos() * (w * 0.28);
                    let y1 = cy + (phase * 0.55).sin() * 14.0;
                    for layer in 0..3 {
                        let r = 68.0 - layer as f32 * 18.0;
                        let mut c: Hsla = rgb(0x39c5cf).into();
                        c.a = 0.055 + layer as f32 * 0.035;
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(x1 - r), px(y1 - r * 0.52)),
                                    size(px(r * 2.0), px(r * 1.04)),
                                ),
                                c,
                            )
                            .corner_radii(px(r)),
                        );
                    }

                    let x2 = cx - (phase * 0.58).cos() * (w * 0.30);
                    let y2 = cy - (phase * 0.68).sin() * 12.0;
                    for layer in 0..3 {
                        let r = 62.0 - layer as f32 * 16.0;
                        let mut c: Hsla = rgb(0xa371f7).into();
                        c.a = 0.055 + layer as f32 * 0.032;
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(x2 - r), px(y2 - r * 0.52)),
                                    size(px(r * 2.0), px(r * 1.04)),
                                ),
                                c,
                            )
                            .corner_radii(px(r)),
                        );
                    }

                    // 2. 斜向镜面炫光扫光（周期性横穿品牌区）
                    let cycle = (phase * 0.48) % 2.4;
                    if cycle < 1.25 {
                        let t = cycle / 1.25;
                        let bx = ox - 70.0 + t * (w + 140.0);
                        let env = (std::f32::consts::PI * t).sin();

                        let mut halo_col: Hsla = rgb(0x58a6ff).into();
                        halo_col.a = 0.13 * env;
                        let mut halo = PathBuilder::fill();
                        halo.move_to(point(px(bx - 26.0), px(oy)));
                        halo.line_to(point(px(bx + 26.0), px(oy)));
                        halo.line_to(point(px(bx - 2.0), px(oy + h)));
                        halo.line_to(point(px(bx - 54.0), px(oy + h)));
                        halo.close();
                        if let Ok(path) = halo.build() {
                            window.paint_path(path, halo_col);
                        }

                        let mut core_col: Hsla = rgb(0xffffff).into();
                        core_col.a = 0.22 * env;
                        let mut core = PathBuilder::fill();
                        core.move_to(point(px(bx - 5.0), px(oy)));
                        core.line_to(point(px(bx + 5.0), px(oy)));
                        core.line_to(point(px(bx - 23.0), px(oy + h)));
                        core.line_to(point(px(bx - 33.0), px(oy + h)));
                        core.close();
                        if let Ok(path) = core.build() {
                            window.paint_path(path, core_col);
                        }
                    }

                    // 3. 底边流动光刃（1.5px 能量脉冲）
                    let edge_t = ((phase * 0.55).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                    let edge_w = w * 0.42;
                    let edge_x = ox + edge_t * (w - edge_w);
                    let mut edge_col: Hsla = rgb(0x58a6ff).into();
                    edge_col.a = 0.48;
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
            .inset_0(),
        )
        // 前景居中文字（» One + v0.1.0-beta）
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(chevron_color)
                        .child("»"),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(Palette::text_primary())
                        .child("Agentone"),
                ),
        )
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(5.))
                .text_xs()
                .text_color(Palette::text_muted())
                .child(format!("v{}-beta", workbench_core::core_version())),
        )
}

#[derive(Clone)]
struct DragProject {
    id: String,
    name: String,
}

#[derive(Clone)]
struct DragSession {
    id: String,
    title: String,
}

struct DragPreview {
    label: String,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py(px(5.))
            .rounded(px(7.))
            .bg(Palette::bg_active())
            .border_1()
            .border_color(Palette::accent_primary())
            .shadow_lg()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(Palette::text_primary())
            .child(self.label.clone())
    }
}

/// 拖拽重排时的间隔亮光插入线（左端光点 + 柔光光晕 + 高亮核心光束）。
fn render_gap_glow_line(is_session: bool) -> AnyElement {
    let mut halo_bg: Hsla = Palette::accent_primary();
    halo_bg.a = 0.24;
    let core_h = if is_session { px(2.) } else { px(2.5) };
    let halo_h = if is_session { px(6.) } else { px(8.) };
    let dot_sz = if is_session { px(5.) } else { px(6.) };

    div()
        .relative()
        .w_full()
        .h(halo_h)
        .flex()
        .items_center()
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(halo_bg),
        )
        .child(
            div()
                .relative()
                .w(dot_sz)
                .h(dot_sz)
                .flex_shrink_0()
                .rounded_full()
                .bg(rgb(0x93c5fd))
                .shadow_sm(),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .h(core_h)
                .rounded_full()
                .bg(rgb(0x6cb6ff))
                .shadow_sm(),
        )
        .into_any_element()
}

fn render_project_drop_slot(
    slot: usize,
    active: bool,
    height_px: f32,
    cx: &mut Context<WorkbenchView>,
) -> AnyElement {
    div()
        .id(SharedString::from(format!("proj-drop-slot-{slot}")))
        .w_full()
        .h(px(height_px))
        .flex()
        .items_center()
        .on_drag_move::<DragProject>(cx.listener(move |this, event: &DragMoveEvent<DragProject>, _, cx| {
            if !event.bounds.contains(&event.event.position) {
                return;
            }
            let drag_id = &event.drag(cx).id;
            let is_noop = this
                .projects
                .iter()
                .position(|p| &p.id == drag_id)
                .is_some_and(|fi| slot == fi || slot == fi + 1);
            this.set_project_drop_slot(if is_noop { None } else { Some(slot) }, cx);
        }))
        .on_drop(cx.listener(move |this, drag: &DragProject, _, cx| {
            this.reorder_project_to_slot(&drag.id, slot, cx);
        }))
        .when(active, |el| el.child(render_gap_glow_line(false)))
        .into_any_element()
}

fn render_session_drop_slot(
    group_project_id: Option<String>,
    slot: usize,
    active: bool,
    cx: &mut Context<WorkbenchView>,
) -> AnyElement {
    let group_id_str = group_project_id.as_deref().unwrap_or("ephemeral");
    let id = SharedString::from(format!("sess-drop-slot-{group_id_str}-{slot}"));
    let group_move = group_project_id.clone();
    let group_drop = group_project_id;

    div()
        .id(id)
        .w_full()
        .h(px(6.))
        .pl(px(12.))
        .flex()
        .items_center()
        .on_drag_move::<DragSession>(cx.listener(move |this, event: &DragMoveEvent<DragSession>, _, cx| {
            if !event.bounds.contains(&event.event.position) {
                return;
            }
            let drag_id = &event.drag(cx).id;
            let from_pos = this
                .sessions
                .iter()
                .filter(|s| match group_move.as_deref() {
                    None => s.ephemeral,
                    Some(pid) => !s.ephemeral && s.project_id == pid,
                })
                .position(|s| &s.id == drag_id);
            let Some(fi) = from_pos else {
                return;
            };
            let next = if slot == fi || slot == fi + 1 {
                None
            } else {
                Some((group_move.clone(), slot))
            };
            this.set_session_drop_slot(next, cx);
        }))
        .on_drop(cx.listener(move |this, drag: &DragSession, _, cx| {
            this.reorder_session_to_slot(&drag.id, group_drop.as_deref(), slot, cx);
        }))
        .when(active, |el| el.child(render_gap_glow_line(true)))
        .into_any_element()
}

fn render_ephemeral_card(
    view: &WorkbenchView,
    active_session_slot: Option<&(Option<String>, usize)>,
    cx: &mut Context<WorkbenchView>,
) -> impl IntoElement {
    let eph_list: Vec<&Session> = view.sessions.iter().filter(|s| s.ephemeral).collect();
    let count = eph_list.len();
    let mut eph_sessions: Vec<AnyElement> = Vec::with_capacity(count * 2 + 1);
    if count > 0 {
        let is_slot_active = |slot: usize| {
            active_session_slot.is_some_and(|(g, s)| g.is_none() && *s == slot)
        };
        eph_sessions.push(render_session_drop_slot(None, 0, is_slot_active(0), cx));
        for (idx, s) in eph_list.iter().enumerate() {
            eph_sessions.push(render_session_row(view, s, idx, None, cx));
            eph_sessions.push(render_session_drop_slot(
                None,
                idx + 1,
                is_slot_active(idx + 1),
                cx,
            ));
        }
    }
    let is_ephemeral_active = view.mode == ViewportMode::Terminal
        && view
            .active_session_id
            .as_deref()
            .is_some_and(|sid| view.sessions.iter().any(|s| s.id == sid && s.ephemeral));

    div()
        .id("ephemeral-card")
        .w_full()
        .min_w_0()
        .rounded(px(12.))
        .bg(if is_ephemeral_active {
            Palette::project_card_bg_active()
        } else {
            Palette::project_card_bg()
        })
        .border_1()
        .border_color(if is_ephemeral_active || count > 0 {
            Palette::project_card_border_active()
        } else {
            Palette::project_card_border()
        })
        .overflow_hidden()
        .child(
            div()
                .id("ephemeral-head")
                .cursor_pointer()
                .px(px(10.))
                .py(px(8.))
                .bg(Palette::project_card_header_bg())
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .hover(|s| s.bg(Palette::project_card_header_hover()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_collapse_ephemeral(cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child(if view.ephemeral_collapsed || count == 0 {
                                    "›"
                                } else {
                                    "⌄"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Palette::speed_cyan())
                                .child("⚡"),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .truncate()
                                .child("临时会话"),
                        )
                        .when(count > 0, |el| {
                            el.child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(5.))
                                    .bg(Palette::badge_soft_bg())
                                    .text_xs()
                                    .text_color(Palette::token_amber())
                                    .child(format!("{count}")),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .child(
                            div()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child("⇧⌘N"),
                        )
                        .child(
                            div()
                                .id("new-ephemeral-sess")
                                .cursor_pointer()
                                .w(px(20.))
                                .h(px(20.))
                                .rounded_full()
                                .bg(Palette::bg_active())
                                .border_1()
                                .border_color(Palette::border_subtle())
                                .hover(|s| s.border_color(Palette::accent_primary()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(Palette::speed_cyan())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_ephemeral_agent_picker(cx);
                                }))
                                .child("+"),
                        ),
                ),
        )
        .when(!view.ephemeral_collapsed && count > 0, |el| {
            el.child(
                div()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .border_t_1()
                    .border_color(Palette::project_card_divider())
                    .px(px(8.))
                    .py(px(4.))
                    .pl(px(12.))
                    .flex()
                    .flex_col()
                    .children(eph_sessions),
            )
        })
}

fn render_session_row(
    view: &WorkbenchView,
    s: &Session,
    row_idx: usize,
    group_project_id: Option<String>,
    cx: &mut Context<WorkbenchView>,
) -> AnyElement {
    let sid = s.id.clone();
    let sid_pin = s.id.clone();
    let sid_rename = s.id.clone();
    let sid_promote = s.id.clone();
    let sid_resume = s.id.clone();
    let sid_close = s.id.clone();
    let group_move = group_project_id.clone();
    let group_drop = group_project_id;
    let drag_sess = DragSession {
        id: s.id.clone(),
        title: s.title.clone(),
    };
    let is_active = view.mode == ViewportMode::Terminal
        && view.active_session_id.as_deref() == Some(s.id.as_str());
    let is_running = s.status == SessionStatus::Running;
    let has_unread = view.unread_sessions.contains(&s.id);
    let colors = Palette::session_status_colors(s.status, is_active, has_unread);
    let status_label = match &s.model {
        Some(m) => format!("{} · {m}", s.status.label()),
        None => s.status.label().to_string(),
    };
    let rel_time = format_relative_time(s.updated_at);

    // 外层容器绘制左侧 1px 垂直连接线 + 水平分支短线（按会话状态联动染色）
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .child(
            div()
                .w(px(12.))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .child(div().w(px(1.)).h_full().bg(colors.tree_line))
                .child(div().w(px(9.)).h(px(1.)).bg(colors.tree_line)),
        )
        .child(
            div()
                .id(SharedString::from(format!("sess-{}", s.id)))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .cursor_pointer()
                .px_2()
                .py(px(7.))
                .rounded(px(8.))
                .bg(colors.bg)
                .border_1()
                .border_color(colors.border)
                .hover(move |st| st.bg(colors.hover_bg))
                .on_drag(drag_sess, |drag, _, _, cx| {
                    cx.new(|_| DragPreview {
                        label: drag.title.clone(),
                    })
                })
                .on_drag_move::<DragSession>(cx.listener(move |this, event: &DragMoveEvent<DragSession>, _, cx| {
                    if !event.bounds.contains(&event.event.position) {
                        return;
                    }
                    let drag_id = &event.drag(cx).id;
                    let from_pos = this
                        .sessions
                        .iter()
                        .filter(|item| match group_move.as_deref() {
                            None => item.ephemeral,
                            Some(pid) => !item.ephemeral && item.project_id == pid,
                        })
                        .position(|item| &item.id == drag_id);
                    let Some(fi) = from_pos else {
                        return;
                    };
                    let top_y = f32::from(event.bounds.origin.y);
                    let h = f32::from(event.bounds.size.height);
                    let edge = (h * 0.28).clamp(8.0, 14.0);
                    let py = f32::from(event.event.position.y);
                    let slot = if py <= top_y + edge {
                        Some(row_idx)
                    } else if py >= top_y + h - edge {
                        Some(row_idx + 1)
                    } else {
                        None
                    };
                    let next = slot.and_then(|s| {
                        if s == fi || s == fi + 1 {
                            None
                        } else {
                            Some((group_move.clone(), s))
                        }
                    });
                    this.set_session_drop_slot(next, cx);
                }))
                .on_drop(cx.listener(move |this, drag: &DragSession, _, cx| {
                    if let Some(slot) = this
                        .session_drop_slot
                        .as_ref()
                        .and_then(|(g, s)| if *g == group_drop { Some(*s) } else { None })
                    {
                        this.reorder_session_to_slot(&drag.id, group_drop.as_deref(), slot, cx);
                    } else {
                        this.set_session_drop_slot(None, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_session(&sid, cx);
                }))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .child(render_provider_badge(
                                    s.agent, 22., 14., 6., is_active,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.title)
                                        .truncate()
                                        .child(s.title.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(2.))
                                .when(has_unread, |el| {
                                    el.child(
                                        div()
                                            .w(px(7.))
                                            .h(px(7.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(colors.unread_dot),
                                    )
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .whitespace_nowrap()
                                        .child(rel_time),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("ren-s-{}", s.id)))
                                        .cursor_pointer()
                                        .px(px(2.))
                                        .rounded(px(3.))
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .hover(|st| st.bg(Palette::bg_active()))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.open_rename_session(&sid_rename, cx);
                                        }))
                                        .child("✎"),
                                )
                                .when(s.ephemeral, |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("promote-s-{}", s.id)))
                                            .cursor_pointer()
                                            .px(px(4.))
                                            .rounded(px(3.))
                                            .bg(Palette::accent_soft_bg())
                                            .text_size(px(10.5))
                                            .text_color(Palette::accent_primary())
                                            .hover(|st| st.bg(Palette::bg_active()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.open_promote_session(&sid_promote, cx);
                                            }))
                                            .child("存"),
                                    )
                                })
                                .when(!s.ephemeral, |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("pin-s-{}", s.id)))
                                            .cursor_pointer()
                                            .px(px(2.))
                                            .rounded(px(3.))
                                            .text_xs()
                                            .text_color(if s.pinned {
                                                Palette::accent_primary()
                                            } else {
                                                Palette::text_muted()
                                            })
                                            .hover(|st| st.bg(Palette::bg_active()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.toggle_pin_session(&sid_pin, cx);
                                            }))
                                            .child("★"),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("res-{}", s.id)))
                                            .cursor_pointer()
                                            .px(px(2.))
                                            .rounded(px(3.))
                                            .text_xs()
                                            .text_color(Palette::text_muted())
                                            .hover(|st| st.bg(Palette::bg_active()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.resume_session(&sid_resume, cx);
                                            }))
                                            .child("↻"),
                                    )
                                })
                                .child(
                                    div()
                                        .id(SharedString::from(format!("cls-{}", s.id)))
                                        .cursor_pointer()
                                        .px(px(3.))
                                        .rounded(px(3.))
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .hover(|st| st.bg(Palette::bg_active()))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.request_close_session(&sid_close, cx);
                                        }))
                                        .child("×"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .mt(px(3.))
                        .pl(px(24.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_xs()
                        .text_color(colors.status_text)
                        .child(if is_running {
                            div()
                                .flex_shrink_0()
                                .text_color(colors.status_dot)
                                .child("⠿")
                                .into_any_element()
                        } else {
                            div()
                                .w(px(5.))
                                .h(px(5.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(colors.status_dot)
                                .into_any_element()
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .truncate()
                                .child(status_label),
                        )
                        .when(s.ephemeral, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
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
                                    .flex_shrink_0()
                                    .px(px(4.))
                                    .rounded(px(3.))
                                    .bg(Palette::accent_soft_bg())
                                    .text_color(Palette::speed_cyan())
                                    .child("WT"),
                            )
                        }),
                ),
        )
        .into_any_element()
}

fn render_project_card(
    view: &WorkbenchView,
    proj: &Project,
    proj_idx: usize,
    active_session_slot: Option<&(Option<String>, usize)>,
    cx: &mut Context<WorkbenchView>,
) -> impl IntoElement {
    let pid_toggle = proj.id.clone();
    let pid_pin = proj.id.clone();
    let pid_new = proj.id.clone();
    let pid_remove = proj.id.clone();
    let pid_diff = proj.id.clone();
    let drag_proj = DragProject {
        id: proj.id.clone(),
        name: proj.name.clone(),
    };

    let git_status = view.git_statuses.get(&proj.id);
    let branch_text = git_status
        .map(|st| st.branch.clone())
        .unwrap_or_else(|| "...".to_string());

    let added = git_status.map(|s| s.total_added).unwrap_or(0);
    let deleted = git_status.map(|s| s.total_deleted).unwrap_or(0);
    let file_count = git_status.map(|s| s.files.len()).unwrap_or(0);

    let is_diff_active = view.mode == ViewportMode::FilesDiff
        && view.active_project_id.as_deref() == Some(proj.id.as_str());
    let is_project_active = is_diff_active
        || (view.mode == ViewportMode::Terminal
            && view.active_session_id.as_deref().is_some_and(|sid| {
                view.sessions
                    .iter()
                    .any(|s| s.id == sid && !s.ephemeral && s.project_id == proj.id)
            }));

    let raw_sessions: Vec<&Session> = view
        .sessions
        .iter()
        .filter(|s| !s.ephemeral && s.project_id == proj.id)
        .collect();
    let sess_count = raw_sessions.len();
    let mut proj_sessions: Vec<AnyElement> = Vec::with_capacity(sess_count * 2 + 1);
    if sess_count > 0 {
        let group_pid = Some(proj.id.clone());
        let is_slot_active = |slot: usize| {
            active_session_slot
                .is_some_and(|(g, s)| g.as_deref() == Some(proj.id.as_str()) && *s == slot)
        };
        proj_sessions.push(render_session_drop_slot(
            group_pid.clone(),
            0,
            is_slot_active(0),
            cx,
        ));
        for (idx, s) in raw_sessions.iter().enumerate() {
            proj_sessions.push(render_session_row(view, s, idx, group_pid.clone(), cx));
            proj_sessions.push(render_session_drop_slot(
                group_pid.clone(),
                idx + 1,
                is_slot_active(idx + 1),
                cx,
            ));
        }
    }

    div()
        .id(SharedString::from(format!("proj-card-{}", proj.id)))
        .w_full()
        .min_w_0()
        .rounded(px(12.))
        .bg(if is_project_active {
            Palette::project_card_bg_active()
        } else {
            Palette::project_card_bg()
        })
        .border_1()
        .border_color(if is_project_active {
            Palette::project_card_border_active()
        } else {
            Palette::project_card_border()
        })
        .overflow_hidden()
        .on_drag(drag_proj, |drag, _, _, cx| {
            cx.new(|_| DragPreview {
                label: drag.name.clone(),
            })
        })
        .on_drag_move::<DragProject>(cx.listener(move |this, event: &DragMoveEvent<DragProject>, _, cx| {
            if !event.bounds.contains(&event.event.position) {
                return;
            }
            let drag_id = &event.drag(cx).id;
            let top_y = f32::from(event.bounds.origin.y);
            let h = f32::from(event.bounds.size.height);
            let edge = (h * 0.25).clamp(12.0, 22.0);
            let py = f32::from(event.event.position.y);
            let slot = if py <= top_y + edge {
                Some(proj_idx)
            } else if py >= top_y + h - edge {
                Some(proj_idx + 1)
            } else {
                None
            };
            let next = slot.filter(|&s| {
                !this
                    .projects
                    .iter()
                    .position(|p| &p.id == drag_id)
                    .is_some_and(|fi| s == fi || s == fi + 1)
            });
            this.set_project_drop_slot(next, cx);
        }))
        .on_drop(cx.listener(move |this, drag: &DragProject, _, cx| {
            if let Some(slot) = this.project_drop_slot {
                this.reorder_project_to_slot(&drag.id, slot, cx);
            } else {
                this.set_project_drop_slot(None, cx);
            }
        }))
        // 卡片头部（下拉箭头 + 文件夹 + 项目名 + 紫色分支胶囊 + 圆形动作图标）
        .child(
            div()
                .id(SharedString::from(format!("proj-head-{}", proj.id)))
                .cursor_pointer()
                .px(px(10.))
                .py(px(8.))
                .bg(Palette::project_card_header_bg())
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .hover(|s| s.bg(Palette::project_card_header_hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_collapse_project(&pid_toggle, cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .child(if proj.collapsed { "›" } else { "⌄" }),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .truncate()
                                .child(proj.name.clone()),
                        )
                        .child(
                            div()
                                .max_w(px(84.))
                                .min_w_0()
                                .overflow_hidden()
                                .flex_shrink_0()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(5.))
                                .bg(Palette::branch_purple_bg())
                                .text_xs()
                                .text_color(Palette::branch_purple())
                                .truncate()
                                .child(format!("⎇ {branch_text}")),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .id(SharedString::from(format!("new-sess-{}", proj.id)))
                                .cursor_pointer()
                                .w(px(20.))
                                .h(px(20.))
                                .rounded_full()
                                .bg(Palette::bg_active())
                                .border_1()
                                .border_color(Palette::border_subtle())
                                .hover(|s| s.border_color(Palette::accent_primary()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(Palette::accent_primary())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_agent_picker(&pid_new, cx);
                                }))
                                .child("+"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("pin-{}", proj.id)))
                                .cursor_pointer()
                                .w(px(20.))
                                .h(px(20.))
                                .rounded_full()
                                .bg(if proj.pinned {
                                    Palette::accent_soft_bg()
                                } else {
                                    Palette::bg_base()
                                })
                                .border_1()
                                .border_color(if proj.pinned {
                                    Palette::border_active()
                                } else {
                                    Palette::border_subtle()
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(if proj.pinned {
                                    Palette::accent_primary()
                                } else {
                                    Palette::text_muted()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_pin_project(&pid_pin, cx);
                                }))
                                .child("★"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("rm-proj-{}", proj.id)))
                                .cursor_pointer()
                                .w(px(18.))
                                .h(px(18.))
                                .rounded_full()
                                .hover(|s| s.bg(Palette::bg_active()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(Palette::text_muted())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.remove_project(&pid_remove, cx);
                                }))
                                .child("×"),
                        ),
                ),
        )
        // 卡片展开区：Files & Diff + 树形会话列表
        .when(!proj.collapsed, |el| {
            el.child(
                div()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .border_t_1()
                    .border_color(Palette::project_card_divider())
                    .px(px(8.))
                    .py(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .id(SharedString::from(format!("diff-entry-{}", proj.id)))
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .cursor_pointer()
                            .px(px(6.))
                            .py(px(5.))
                            .rounded(px(6.))
                            .bg(if is_diff_active {
                                Palette::bg_active()
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(|s| s.bg(Palette::bg_card_hover()))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .text_xs()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_diff_for_project(&pid_diff, cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .w(px(6.))
                                            .h(px(6.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(if file_count > 0 {
                                                Palette::status_badge()
                                            } else {
                                                Palette::text_muted()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .truncate()
                                            .text_color(Palette::text_muted())
                                            .child("Files & Diff"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .when(file_count > 0, |stats| {
                                        stats
                                            .child(
                                                div()
                                                    .text_color(Palette::status_running())
                                                    .whitespace_nowrap()
                                                    .child(format!("+{added}")),
                                            )
                                            .child(
                                                div()
                                                    .text_color(Palette::status_deleted())
                                                    .whitespace_nowrap()
                                                    .child(format!("-{deleted}")),
                                            )
                                            .child(
                                                div()
                                                    .px(px(4.))
                                                    .rounded(px(4.))
                                                    .bg(Palette::badge_soft_bg())
                                                    .border_1()
                                                    .border_color(Palette::status_badge())
                                                    .text_color(Palette::token_amber())
                                                    .whitespace_nowrap()
                                                    .child(format!("{file_count}")),
                                            )
                                    })
                                    .child(
                                        div()
                                            .px(px(4.))
                                            .rounded(px(4.))
                                            .bg(Palette::bg_base())
                                            .border_1()
                                            .border_color(Palette::border_subtle())
                                            .text_color(Palette::text_muted())
                                            .whitespace_nowrap()
                                            .child("⌘O"),
                                    ),
                            ),
                    )
                    .when(!proj_sessions.is_empty(), |el| {
                        el.child(
                            div()
                                .w_full()
                                .min_w_0()
                                .pl(px(4.))
                                .flex()
                                .flex_col()
                                .children(proj_sessions),
                        )
                    }),
            )
        })
}

/// Apple macOS 原生风格弹层：Inset Grouped 新建会话 Sheet 与居中 NSAlert 关闭确认弹窗（支持 Esc / Enter）。
pub fn render_modals(view: &WorkbenchView, cx: &mut Context<WorkbenchView>) -> Option<AnyElement> {
    let mut backdrop: Hsla = rgb(0x06080d).into();
    backdrop.a = 0.52;

    let mut glass_border: Hsla = rgb(0xffffff).into();
    glass_border.a = 0.12;

    let mut subtle_row_sep: Hsla = rgb(0xffffff).into();
    subtle_row_sep.a = 0.06;

    let mut subtle_btn_bg: Hsla = rgb(0xffffff).into();
    subtle_btn_bg.a = 0.09;

    let mut subtle_btn_hover: Hsla = rgb(0xffffff).into();
    subtle_btn_hover.a = 0.14;

    if let Some(target) = view.agent_picker_target.clone() {
        let is_ephemeral = matches!(target, AgentPickerTarget::Ephemeral);
        let modal_title = if is_ephemeral {
            "新建临时会话"
        } else {
            "新建会话"
        };
        let subtitle = match &target {
            AgentPickerTarget::Project(pid) => view
                .projects
                .iter()
                .find(|p| p.id == *pid)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "当前项目".to_string()),
            AgentPickerTarget::Ephemeral => {
                "独立 /tmp 沙盒 · 不落盘 · 退出自动清理".to_string()
            }
        };

        let all_agents = AgentKind::all();
        let last_idx = all_agents.len().saturating_sub(1);
        let options: Vec<AnyElement> = all_agents
            .iter()
            .enumerate()
            .map(|(idx, &kind)| {
                let adapter = view.agents.get(kind);
                let target_c = target.clone();

                div()
                    .id(SharedString::from(format!("pick-agent-{}", kind.as_str())))
                    .cursor_pointer()
                    .px_3()
                    .py(px(9.))
                    .when(idx < last_idx, |el| {
                        el.border_b_1().border_color(subtle_row_sep)
                    })
                    .hover(|s| s.bg(subtle_btn_bg))
                    .flex()
                    .items_center()
                    .justify_between()
                    .on_click(cx.listener(move |this, _, _, cx| match &target_c {
                        AgentPickerTarget::Project(pid) => {
                            this.create_session_for_project(pid, kind, cx);
                        }
                        AgentPickerTarget::Ephemeral => {
                            this.create_ephemeral_session(kind, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(render_provider_badge(kind, 26., 16., 6., false))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Palette::text_primary())
                                    .child(adapter.display_name()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(Palette::text_muted())
                                    .child(adapter.command()),
                            )
                            .child(div().text_xs().text_color(Palette::text_muted()).child("›")),
                    )
                    .into_any_element()
            })
            .collect();

        let wt_on = view.new_session_use_worktree;

        return Some(
            div()
                .id("agent-picker-backdrop")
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
                        .id("agent-picker-box")
                        .w(px(340.))
                        .rounded(px(14.))
                        .bg(rgb(0x1b1f2c))
                        .border_1()
                        .border_color(glass_border)
                        .shadow_xl()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }))
                        // macOS Sheet 居中顶栏
                        .child(
                            div()
                                .relative()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(Palette::text_primary())
                                        .child(modal_title),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .child(subtitle),
                                )
                                .child(
                                    div()
                                        .id("close-picker-btn")
                                        .cursor_pointer()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .w(px(22.))
                                        .h(px(22.))
                                        .rounded_full()
                                        .bg(subtle_btn_bg)
                                        .hover(|s| s.bg(subtle_btn_hover))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_modals(cx);
                                        }))
                                        .child("✕"),
                                ),
                        )
                        // 可选自定义会话名称输入框（留空则按首条提问自动命名）
                        .when_some(view.new_session_name_input.clone(), |el, inp| {
                            el.child(Input::new(&inp))
                        })
                        // macOS 原生药丸 Switch 开关（仅项目会话提供 Worktree 隔离）
                        .when(!is_ephemeral, |el| {
                            el.child(
                                div()
                                    .id("toggle-new-worktree")
                                    .cursor_pointer()
                                    .px_3()
                                    .py(px(9.))
                                    .rounded(px(10.))
                                    .bg(rgb(0x222738))
                                    .border_1()
                                    .border_color(subtle_row_sep)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_new_session_worktree(cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(Palette::text_primary())
                                                    .child("独立 Git Worktree"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(Palette::text_muted())
                                                    .child("与主工作区隔离，关闭会话自动清理"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(34.))
                                            .h(px(20.))
                                            .p(px(2.))
                                            .rounded_full()
                                            .bg(if wt_on {
                                                rgb(0x30d158)
                                            } else {
                                                rgb(0x3a4156)
                                            })
                                            .flex()
                                            .items_center()
                                            .when(wt_on, |el| el.justify_end())
                                            .child(
                                                div()
                                                    .w(px(16.))
                                                    .h(px(16.))
                                                    .rounded_full()
                                                    .bg(rgb(0xffffff))
                                                    .shadow_sm(),
                                            ),
                                    ),
                            )
                        })
                        // Inset Grouped 适配器列表
                        .child(
                            div()
                                .rounded(px(10.))
                                .bg(rgb(0x222738))
                                .border_1()
                                .border_color(subtle_row_sep)
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .children(options),
                        ),
                )
                .into_any_element(),
        );
    }

    if let Some(sid) = view.rename_session_id.as_deref() {
        let sess = view.sessions.iter().find(|s| s.id == sid);
        let agent_kind = sess.map(|s| s.agent).unwrap_or(AgentKind::Antigravity);
        let mut badge_bg: Hsla = rgb(0xffffff).into();
        badge_bg.a = 0.06;

        return Some(
            div()
                .id("rename-sess-backdrop")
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
                        .id("rename-sess-box")
                        .w(px(320.))
                        .rounded(px(14.))
                        .bg(rgb(0x1d212f))
                        .border_1()
                        .border_color(glass_border)
                        .shadow_xl()
                        .px_5()
                        .pt_5()
                        .pb_4()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }))
                        .child(
                            div()
                                .w(px(40.))
                                .h(px(40.))
                                .rounded(px(10.))
                                .bg(badge_bg)
                                .border_1()
                                .border_color(glass_border)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(render_provider_icon(agent_kind, 24.)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .child("重命名会话"),
                        )
                        .when_some(view.rename_input.clone(), |el, inp| {
                            el.child(div().w_full().child(Input::new(&inp)))
                        })
                        .child(
                            div()
                                .w_full()
                                .pt_1()
                                .flex()
                                .gap_2()
                                .child(
                                    div()
                                        .id("cancel-rename-sess")
                                        .flex_1()
                                        .h(px(30.))
                                        .cursor_pointer()
                                        .rounded(px(7.))
                                        .bg(subtle_btn_bg)
                                        .border_1()
                                        .border_color(subtle_row_sep)
                                        .hover(|s| s.bg(subtle_btn_hover))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(Palette::text_primary())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_modals(cx);
                                        }))
                                        .child("取消"),
                                )
                                .child(
                                    div()
                                        .id("confirm-rename-sess")
                                        .flex_1()
                                        .h(px(30.))
                                        .cursor_pointer()
                                        .rounded(px(7.))
                                        .bg(Palette::accent_primary())
                                        .hover(|s| s.bg(rgb(0x6cb6ff)))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xffffff))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_rename_session(cx);
                                        }))
                                        .child("保存"),
                                ),
                        ),
                )
                .into_any_element(),
        );
    }

    if let Some(sid) = view.promote_session_id.clone() {
        let sess_title = view
            .sessions
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.title.clone())
            .unwrap_or_else(|| "临时会话".to_string());
        let last_idx = view.projects.len().saturating_sub(1);
        let proj_rows: Vec<AnyElement> = view
            .projects
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let sid_c = sid.clone();
                let pid_c = p.id.clone();
                div()
                    .id(SharedString::from(format!("promote-proj-{}", p.id)))
                    .cursor_pointer()
                    .px_3()
                    .py(px(9.))
                    .when(idx < last_idx, |el| {
                        el.border_b_1().border_color(subtle_row_sep)
                    })
                    .hover(|s| s.bg(subtle_btn_bg))
                    .flex()
                    .items_center()
                    .justify_between()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.promote_session_to_project(&sid_c, &pid_c, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(Palette::text_primary())
                            .truncate()
                            .child(p.name.clone()),
                    )
                    .child(div().text_xs().text_color(Palette::text_muted()).child("›"))
                    .into_any_element()
            })
            .collect();
        let sid_new_dir = sid.clone();

        return Some(
            div()
                .id("promote-sess-backdrop")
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
                        .id("promote-sess-box")
                        .w(px(340.))
                        .rounded(px(14.))
                        .bg(rgb(0x1b1f2c))
                        .border_1()
                        .border_color(glass_border)
                        .shadow_xl()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }))
                        .child(
                            div()
                                .relative()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(Palette::text_primary())
                                        .child("保留临时会话"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .truncate()
                                        .child(format!("将「{sess_title}」归入持久项目")),
                                )
                                .child(
                                    div()
                                        .id("close-promote-btn")
                                        .cursor_pointer()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .w(px(22.))
                                        .h(px(22.))
                                        .rounded_full()
                                        .bg(subtle_btn_bg)
                                        .hover(|s| s.bg(subtle_btn_hover))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_modals(cx);
                                        }))
                                        .child("✕"),
                                ),
                        )
                        .when(!proj_rows.is_empty(), |el| {
                            el.child(
                                div()
                                    .rounded(px(10.))
                                    .bg(rgb(0x222738))
                                    .border_1()
                                    .border_color(subtle_row_sep)
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .children(proj_rows),
                            )
                        })
                        .child(
                            div()
                                .id("promote-pick-dir")
                                .cursor_pointer()
                                .px_3()
                                .py(px(9.))
                                .rounded(px(10.))
                                .bg(subtle_btn_bg)
                                .border_1()
                                .border_color(subtle_row_sep)
                                .hover(|s| s.bg(subtle_btn_hover))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Palette::accent_primary())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.promote_session_to_new_folder(&sid_new_dir, cx);
                                }))
                                .child("+ 选择本地目录作为新项目…"),
                        ),
                )
                .into_any_element(),
        );
    }

    if let Some(sid) = view.confirm_close_session_id.as_deref() {
        let sess = view.sessions.iter().find(|s| s.id == sid);
        let title = sess
            .map(|s| s.title.clone())
            .unwrap_or_else(|| "当前会话".to_string());
        let is_ephemeral = sess.is_some_and(|s| s.ephemeral);
        let has_worktree = sess.is_some_and(|s| s.worktree_path.is_some());
        let agent_kind = sess.map(|s| s.agent).unwrap_or(AgentKind::Antigravity);

        let modal_title = if is_ephemeral {
            "关闭临时会话"
        } else {
            "关闭会话"
        };
        let desc = if is_ephemeral {
            "将停止运行中的进程，并自动清理该会话的临时沙盒目录。"
        } else if has_worktree {
            "将停止运行中的进程，并自动清理该会话关联的独立 Git Worktree。"
        } else {
            "将停止运行中的进程并关闭此终端，关闭后无法恢复当前输出。"
        };

        let mut danger_bg: Hsla = rgb(0xf85149).into();
        danger_bg.a = 0.16;
        let mut danger_hover: Hsla = rgb(0xf85149).into();
        danger_hover.a = 0.28;
        let mut danger_border: Hsla = rgb(0xf85149).into();
        danger_border.a = 0.45;
        let mut danger_focus_border: Hsla = rgb(0xff7b72).into();
        danger_focus_border.a = 0.92;
        let mut cancel_focus_bg: Hsla = rgb(0x4285f4).into();
        cancel_focus_bg.a = 0.22;
        let mut cancel_focus_hover: Hsla = rgb(0x4285f4).into();
        cancel_focus_hover.a = 0.34;
        let mut cancel_focus_border: Hsla = rgb(0x58a6ff).into();
        cancel_focus_border.a = 0.75;
        let selected = view.close_confirm_selected_action;
        let footer_hint = if selected == 0 {
            "Tab 切换 · Space/↵ 取消"
        } else {
            "Tab 切换 · Space/↵ 确认"
        };

        return Some(
            div()
                .id("close-confirm-backdrop")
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
                    // 与 Agentone 暗黑靛蓝风格一致的精致确认卡片（372px 宽，顶栏+正文+底栏分割）
                    div()
                        .id("close-confirm-box")
                        .w(px(372.))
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
                                // 顶行：Agent 徽标 + 标题 + 会话名 + ESC 键帽
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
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
                                                    agent_kind, 28., 17., 7., false,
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
                                                                .child(modal_title),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(Palette::text_muted())
                                                                .truncate()
                                                                .child(title),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("close-confirm-x")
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
                                // 说明正文
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::text_muted())
                                        .child(desc),
                                ),
                        )
                        // 底部操作栏（与 About 弹层统一风格）
                        .child(
                            div()
                                .px_4()
                                .py(px(10.))
                                .bg(rgb(0x11141f))
                                .border_t_1()
                                .border_color(Palette::border_subtle())
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(Palette::text_muted())
                                        .child(footer_hint),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .id("cancel-close-sess")
                                                .h(px(28.))
                                                .px_3()
                                                .cursor_pointer()
                                                .rounded(px(7.))
                                                .bg(if selected == 0 {
                                                    cancel_focus_bg
                                                } else {
                                                    Palette::bg_card()
                                                })
                                                .border_1()
                                                .border_color(if selected == 0 {
                                                    cancel_focus_border
                                                } else {
                                                    Palette::border_subtle()
                                                })
                                                .hover(move |s| {
                                                    s.bg(if selected == 0 {
                                                        cancel_focus_hover
                                                    } else {
                                                        Palette::bg_active()
                                                    })
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .font_weight(if selected == 0 {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::MEDIUM
                                                })
                                                .text_color(Palette::text_primary())
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.dismiss_modals(cx);
                                                }))
                                                .child("取消"),
                                        )
                                        .child(
                                            div()
                                                .id("confirm-close-sess")
                                                .h(px(28.))
                                                .px_3()
                                                .cursor_pointer()
                                                .rounded(px(7.))
                                                .bg(if selected == 1 {
                                                    danger_hover
                                                } else {
                                                    danger_bg
                                                })
                                                .border_1()
                                                .border_color(if selected == 1 {
                                                    danger_focus_border
                                                } else {
                                                    danger_border
                                                })
                                                .hover(move |s| s.bg(danger_hover))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(0xff7b72))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.confirm_close_session(cx);
                                                }))
                                                .child("关闭会话"),
                                        ),
                                ),
                        ),
                )
                .into_any_element(),
        );
    }

    None
}
