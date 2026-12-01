use anyhow::{Context, Result};
use arboard::Clipboard;
use chrono::Utc;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

/// 将选中文本复制到 macOS 系统剪贴板。
pub fn copy_text(text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let mut clipboard = Clipboard::new().context("failed to open system clipboard")?;
    clipboard
        .set_text(text.to_string())
        .context("failed to write text to clipboard")?;
    Ok(())
}

/// 读取剪贴板用于终端粘贴：
/// 1. 若包含图片，则编码为 PNG 写入 `/tmp/agent-workbench/clip-<ts>.png` 并返回转义后的路径；
/// 2. 否则读取文本（若开启 bracketed paste 模式则自动包裹转义序列）。
pub fn read_paste_bytes(bracketed_paste: bool) -> Result<Option<Vec<u8>>> {
    let mut clipboard = Clipboard::new().context("failed to open system clipboard")?;

    if let Ok(img) = clipboard.get_image() {
        let path = save_rgba_to_temp_png(img.width, img.height, &img.bytes)?;
        let escaped = shell_escape_path(&path);
        return Ok(Some(escaped.into_bytes()));
    }

    if let Ok(text) = clipboard.get_text()
        && !text.is_empty()
    {
        if bracketed_paste {
            let mut out = Vec::with_capacity(text.len() + 12);
            out.extend_from_slice(b"\x1b[200~");
            out.extend_from_slice(text.as_bytes());
            out.extend_from_slice(b"\x1b[201~");
            return Ok(Some(out));
        }
        return Ok(Some(text.into_bytes()));
    }

    Ok(None)
}

pub fn save_rgba_to_temp_png(width: usize, height: usize, rgba: &[u8]) -> Result<PathBuf> {
    let dir = PathBuf::from("/tmp/agent-workbench");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("clip-{}.png", Utc::now().timestamp_millis()));
    let file = File::create(&path)?;
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    Ok(path)
}

pub fn shell_escape_path(path: &std::path::Path) -> String {
    let s = path.to_string_lossy();
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_'))
    {
        s.into_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_rgba_image_to_valid_png_and_escapes_path() {
        let rgba = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let path = save_rgba_to_temp_png(2, 2, &rgba).expect("write png");
        assert!(path.exists());
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let escaped = shell_escape_path(&path);
        assert!(escaped.contains("/tmp/agent-workbench/clip-"));
        let _ = std::fs::remove_file(&path);
    }
}
