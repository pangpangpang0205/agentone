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
}
