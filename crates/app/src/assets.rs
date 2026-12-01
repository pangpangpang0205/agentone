use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

const ICON_ANTIGRAVITY: &[u8] = include_bytes!("../assets/icons/antigravity.png");
const ICON_CLAUDE: &[u8] = include_bytes!("../assets/icons/claude.png");
const ICON_OPENAI: &[u8] = include_bytes!("../assets/icons/openai.png");
const ICON_GEMINI: &[u8] = include_bytes!("../assets/icons/gemini.png");

pub const PATH_ANTIGRAVITY: &str = "icons/providers/antigravity.png";
pub const PATH_CLAUDE: &str = "icons/providers/claude.png";
pub const PATH_OPENAI: &str = "icons/providers/openai.png";
pub const PATH_GEMINI: &str = "icons/providers/gemini.png";

const PROVIDER_ICON_PATHS: &[&str] = &[
    PATH_ANTIGRAVITY,
    PATH_CLAUDE,
    PATH_OPENAI,
    PATH_GEMINI,
];

/// 组合资源加载器：优先加载应用内嵌的模型代理商官方图标，其余回退到 `gpui_kit::assets::Assets`。
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes = match path {
            PATH_ANTIGRAVITY => Some(ICON_ANTIGRAVITY),
            PATH_CLAUDE => Some(ICON_CLAUDE),
            PATH_OPENAI => Some(ICON_OPENAI),
            PATH_GEMINI => Some(ICON_GEMINI),
            _ => None,
        };
        if let Some(data) = bytes {
            return Ok(Some(Cow::Borrowed(data)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::Assets.list(path)?;
        for &p in PROVIDER_ICON_PATHS {
            if p.starts_with(path) {
                items.push(SharedString::from(p));
            }
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_embedded_provider_png_icons() {
        for &path in PROVIDER_ICON_PATHS {
            let bytes = AppAssets
                .load(path)
                .expect("asset load should succeed")
                .expect("provider icon should exist");
            assert!(
                bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                "{path} should be a valid PNG"
            );
        }
    }
}
