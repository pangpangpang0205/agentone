use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

/// 临时会话沙盒根目录名（位于系统临时目录下）。
pub const SCRATCH_ROOT_NAME: &str = "agentone-scratch";

/// 返回临时会话沙盒根目录 `<temp_dir>/agentone-scratch`。
pub fn scratch_root() -> PathBuf {
    std::env::temp_dir().join(SCRATCH_ROOT_NAME)
}

/// 为临时会话创建独立的 `/tmp` 沙盒目录。
pub fn create_scratch_dir(session_short_id: &str) -> Result<PathBuf> {
    let clean_id: String = session_short_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(12)
        .collect();
    if clean_id.is_empty() {
        bail!("invalid session short id for scratch dir");
    }

    let root = scratch_root();
    std::fs::create_dir_all(&root)
        .with_context(|| format!("failed to create scratch root {}", root.display()))?;
    let dir = root.join(&clean_id);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create scratch dir {}", dir.display()))?;
    Ok(dir)
}

/// 严格校验目标路径位于 `scratch_root()` 之内后安全删除该沙盒目录。
pub fn remove_scratch_dir(path: &Path) -> Result<()> {
    let root = scratch_root();
    if !root.exists() {
        return Ok(());
    }
    let canon_root = root.canonicalize().unwrap_or_else(|_| root.clone());

    let is_inside = if path.exists() {
        let canon_path = path
            .canonicalize()
            .with_context(|| format!("failed to canonicalize {}", path.display()))?;
        canon_path != canon_root && canon_path.starts_with(&canon_root)
    } else if let Some(parent) = path.parent() {
        if parent.exists() {
            let canon_parent = parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf());
            canon_parent == canon_root || canon_parent.starts_with(&canon_root)
        } else {
            path != root && path.starts_with(&root)
        }
    } else {
        false
    };

    if !is_inside {
        bail!(
            "refusing to remove path outside scratch root: {}",
            path.display()
        );
    }

    if path.exists() {
        std::fs::remove_dir_all(path)
            .with_context(|| format!("failed to remove scratch dir {}", path.display()))?;
    }
    Ok(())
}

/// 仅当沙盒目录为空时删除（用于临时会话转正后，若用户已生成文件则保留目录以免数据丢失）。
pub fn remove_scratch_dir_if_empty(path: &Path) {
    let Ok(mut entries) = std::fs::read_dir(path) else {
        return;
    };
    if entries.next().is_none() {
        let _ = remove_scratch_dir(path);
    }
}

/// 应用启动时清理上次异常退出遗留的旧临时沙盒目录。
pub fn cleanup_stale_scratch_dirs() {
    let root = scratch_root();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let _ = remove_scratch_dir(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn create_and_remove_scratch_dir() {
        let sid = format!("t-{}", &Uuid::new_v4().to_string()[..8]);
        let dir = create_scratch_dir(&sid).expect("create scratch dir");
        assert!(dir.exists());
        assert!(dir.starts_with(scratch_root()));

        std::fs::write(dir.join("note.txt"), "hello").unwrap();
        remove_scratch_dir(&dir).expect("remove scratch dir");
        assert!(!dir.exists());
    }

    #[test]
    fn remove_scratch_dir_rejects_outside_root() {
        let outside = std::env::temp_dir().join(format!("agentone-outside-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&outside).unwrap();
        let res = remove_scratch_dir(&outside);
        assert!(res.is_err());
        assert!(outside.exists());
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn remove_if_empty_preserves_non_empty() {
        let sid = format!("k-{}", &Uuid::new_v4().to_string()[..8]);
        let dir = create_scratch_dir(&sid).expect("create scratch dir");
        let file = dir.join("artifact.txt");
        std::fs::write(&file, "keep me").unwrap();

        remove_scratch_dir_if_empty(&dir);
        assert!(dir.exists());
        assert!(file.exists());

        std::fs::remove_file(&file).unwrap();
        remove_scratch_dir_if_empty(&dir);
        assert!(!dir.exists());
    }
}
