use gpui_kit::{Hsla, rgb};

/// 参考图复刻的高密度暗黑靛蓝体系色彩 Token。
pub struct Palette;

impl Palette {
    pub fn bg_base() -> Hsla {
        rgb(0x13151e).into()
    }
    pub fn bg_sidebar() -> Hsla {
        rgb(0x161923).into()
    }
    pub fn bg_card() -> Hsla {
        rgb(0x1b1f2e).into()
    }
    pub fn bg_card_hover() -> Hsla {
        rgb(0x212638).into()
    }
    /// 侧边栏项目卡片半透明玻璃底色（常规态）
    pub fn project_card_bg() -> Hsla {
        let mut c: Hsla = rgb(0x23283d).into();
        c.a = 0.42;
        c
    }
    /// 侧边栏项目卡片半透明玻璃底色（当前活跃项目）
    pub fn project_card_bg_active() -> Hsla {
        let mut c: Hsla = rgb(0x262d45).into();
        c.a = 0.56;
        c
    }
    /// 侧边栏项目卡片顶部标题栏微透明底色
    pub fn project_card_header_bg() -> Hsla {
        let mut c: Hsla = rgb(0xffffff).into();
        c.a = 0.03;
        c
    }
    /// 侧边栏项目卡片顶部标题栏悬停底色
    pub fn project_card_header_hover() -> Hsla {
        let mut c: Hsla = rgb(0xffffff).into();
        c.a = 0.07;
        c
    }
    /// 侧边栏项目卡片半透明外描边（常规态）
    pub fn project_card_border() -> Hsla {
        let mut c: Hsla = rgb(0xb8c4e8).into();
        c.a = 0.11;
        c
    }
    /// 侧边栏项目卡片半透明外描边（当前活跃项目）
    pub fn project_card_border_active() -> Hsla {
        let mut c: Hsla = rgb(0xa8b8f0).into();
        c.a = 0.28;
        c
    }
    /// 侧边栏项目卡片内部半透明分割线
    pub fn project_card_divider() -> Hsla {
        let mut c: Hsla = rgb(0xb8c4e8).into();
        c.a = 0.08;
        c
    }
    pub fn bg_active() -> Hsla {
        rgb(0x20273d).into()
    }
    pub fn border_subtle() -> Hsla {
        rgb(0x272d40).into()
    }
    pub fn border_active() -> Hsla {
        rgb(0x3b63a8).into()
    }
    pub fn text_primary() -> Hsla {
        rgb(0xe6eaf2).into()
    }
    pub fn text_muted() -> Hsla {
        rgb(0x848ea3).into()
    }
    pub fn accent_primary() -> Hsla {
        rgb(0x58a6ff).into()
    }
    pub fn branch_purple() -> Hsla {
        rgb(0xb88ae8).into()
    }
    pub fn branch_purple_bg() -> Hsla {
        let mut c: Hsla = rgb(0xb88ae8).into();
        c.a = 0.14;
        c
    }
    pub fn status_running() -> Hsla {
        rgb(0x3fb950).into()
    }
    pub fn status_running_blue() -> Hsla {
        rgb(0x6cb6ff).into()
    }
    pub fn status_ready() -> Hsla {
        rgb(0x3fb950).into()
    }
    pub fn status_deleted() -> Hsla {
        rgb(0xf85149).into()
    }
    pub fn status_badge() -> Hsla {
        rgb(0xd29922).into()
    }
    pub fn token_amber() -> Hsla {
        rgb(0xe3b341).into()
    }
    pub fn cost_coral() -> Hsla {
        rgb(0xf0886f).into()
    }
    pub fn speed_cyan() -> Hsla {
        rgb(0x56d4dd).into()
    }
    pub fn diff_add_bg() -> Hsla {
        let mut c: Hsla = rgb(0x3fb950).into();
        c.a = 0.12;
        c
    }
    pub fn diff_del_bg() -> Hsla {
        let mut c: Hsla = rgb(0xf85149).into();
        c.a = 0.12;
        c
    }
    pub fn diff_hunk_bg() -> Hsla {
        let mut c: Hsla = rgb(0x58a6ff).into();
        c.a = 0.10;
        c
    }
    pub fn badge_soft_bg() -> Hsla {
        let mut c: Hsla = rgb(0xd29922).into();
        c.a = 0.16;
        c
    }
    pub fn accent_soft_bg() -> Hsla {
        let mut c: Hsla = rgb(0x58a6ff).into();
        c.a = 0.16;
        c
    }

    /// 侧边栏会话行的状态联动色板（半透明底色 + 描边 + 悬停态 + 左侧 L 形连接线 + 标题与状态文字）。
    pub fn session_status_colors(
        status: workbench_core::model::SessionStatus,
        is_active: bool,
        has_unread: bool,
    ) -> SessionStatusColors {
        use workbench_core::model::SessionStatus;
        let alpha = |hex: u32, a: f32| -> Hsla {
            let mut c: Hsla = rgb(hex).into();
            c.a = a;
            c
        };

        match status {
            // 运行中：电光蓝 / 冰青
            SessionStatus::Running => SessionStatusColors {
                bg: alpha(0x58a6ff, if is_active { 0.18 } else { 0.11 }),
                hover_bg: alpha(0x58a6ff, if is_active { 0.22 } else { 0.16 }),
                border: alpha(0x58a6ff, if is_active { 0.68 } else { 0.38 }),
                tree_line: alpha(0x58a6ff, if is_active { 0.72 } else { 0.52 }),
                title: Self::text_primary(),
                status_dot: Self::status_running_blue(),
                status_text: Self::status_running_blue(),
                unread_dot: Self::status_running_blue(),
            },
            // 需人工介入：琥珀橙 / 暖黄
            SessionStatus::NeedsAttention => SessionStatusColors {
                bg: alpha(0xf59e0b, if is_active { 0.20 } else { 0.13 }),
                hover_bg: alpha(0xf59e0b, if is_active { 0.25 } else { 0.18 }),
                border: alpha(0xf59e0b, if is_active { 0.75 } else { 0.48 }),
                tree_line: alpha(0xf59e0b, if is_active { 0.80 } else { 0.62 }),
                title: Self::text_primary(),
                status_dot: rgb(0xfbbf24).into(),
                status_text: rgb(0xfbbf24).into(),
                unread_dot: rgb(0xfbbf24).into(),
            },
            // 刚完成未读（Ready + unread）：翡翠绿
            SessionStatus::Ready if has_unread => SessionStatusColors {
                bg: alpha(0x3fb950, if is_active { 0.18 } else { 0.11 }),
                hover_bg: alpha(0x3fb950, if is_active { 0.22 } else { 0.16 }),
                border: alpha(0x3fb950, if is_active { 0.68 } else { 0.42 }),
                tree_line: alpha(0x3fb950, if is_active { 0.72 } else { 0.56 }),
                title: Self::text_primary(),
                status_dot: Self::status_ready(),
                status_text: Self::status_ready(),
                unread_dot: Self::status_ready(),
            },
            // 普通空闲就绪：保持通透无框，选中时呈现蓝紫高亮框
            SessionStatus::Ready => SessionStatusColors {
                bg: if is_active {
                    alpha(0x58a6ff, 0.12)
                } else {
                    gpui_kit::transparent_black()
                },
                hover_bg: Self::bg_card_hover(),
                border: if is_active {
                    alpha(0x7aa2f7, 0.52)
                } else {
                    gpui_kit::transparent_black()
                },
                tree_line: if is_active {
                    alpha(0x7aa2f7, 0.55)
                } else {
                    Self::border_subtle()
                },
                title: Self::text_primary(),
                status_dot: Self::status_ready(),
                status_text: Self::text_muted(),
                unread_dot: Self::status_ready(),
            },
            // 已退出：低调柔灰，与活跃会话拉开层级
            SessionStatus::Exited => SessionStatusColors {
                bg: alpha(0x6e7681, if is_active { 0.14 } else { 0.06 }),
                hover_bg: alpha(0x6e7681, if is_active { 0.18 } else { 0.11 }),
                border: alpha(0x6e7681, if is_active { 0.45 } else { 0.20 }),
                tree_line: alpha(0x6e7681, if is_active { 0.45 } else { 0.28 }),
                title: rgb(0x9aa3b5).into(),
                status_dot: rgb(0x8b949e).into(),
                status_text: rgb(0x7d8590).into(),
                unread_dot: rgb(0x8b949e).into(),
            },
        }
    }
}

/// 侧边栏单条会话行随状态变化的配色集合。
#[derive(Clone, Copy)]
pub struct SessionStatusColors {
    pub bg: Hsla,
    pub hover_bg: Hsla,
    pub border: Hsla,
    pub tree_line: Hsla,
    pub title: Hsla,
    pub status_dot: Hsla,
    pub status_text: Hsla,
    pub unread_dot: Hsla,
}
