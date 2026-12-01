use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// 在 `<repo>/.worktrees/<short_id>` 创建独立 Git Worktree，避免同仓库并行 Agent 互相覆盖文件。
pub fn create_session_worktree(repo_path: &Path, session_short_id: &str) -> Result<PathBuf> {
    let clean_id: String = session_short_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(12)
        .collect();
    if clean_id.is_empty() {
        bail!("invalid session short id for worktree");
    }

    let wt_root = repo_path.join(".worktrees");
    std::fs::create_dir_all(&wt_root)
        .with_context(|| format!("failed to create worktree root {}", wt_root.display()))?;
    let wt_path = wt_root.join(&clean_id);
    if wt_path.exists() {
        return Ok(wt_path);
    }

    let branch_name = format!("wt/{clean_id}");
    let out = Command::new("git")
        .args(["worktree", "add", "-b", &branch_name])
        .arg(&wt_path)
        .arg("HEAD")
        .current_dir(repo_path)
        .output()
        .context("failed to execute git worktree add")?;

    if !out.status.success() {
        // 若分支已存在，回退为 detached HEAD 创建 worktree
        let fallback = Command::new("git")
            .args(["worktree", "add", "--detach"])
            .arg(&wt_path)
            .arg("HEAD")
            .current_dir(repo_path)
            .output()
            .context("failed to execute git worktree add --detach")?;
        if !fallback.status.success() {
            bail!(
                "git worktree add failed: {}",
                String::from_utf8_lossy(&fallback.stderr)
            );
        }
    }

    Ok(wt_path)
}

/// 会话关闭后一键清理独立 Git Worktree（并清理残余分支与 prune）。
pub fn remove_session_worktree(repo_path: &Path, worktree_path: &Path) -> Result<()> {
    let _ = Command::new("git")
        .args(["worktree", "remove", "--force"])
        .arg(worktree_path)
        .current_dir(repo_path)
        .output();

    if worktree_path.exists() {
        let _ = std::fs::remove_dir_all(worktree_path);
    }

    let _ = Command::new("git")
        .args(["worktree", "prune"])
        .current_dir(repo_path)
        .output();

    if let Some(id) = worktree_path.file_name().and_then(|n| n.to_str()) {
        let branch = format!("wt/{id}");
        let _ = Command::new("git")
            .args(["branch", "-D", &branch])
            .current_dir(repo_path)
            .output();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn dual_worktrees_isolate_concurrent_edits_and_clean_up() {
        let dir = std::env::temp_dir().join(format!("onerust-wt-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git failed");
            assert!(out.status.success(), "git {:?} failed", args);
        };

        run_git(&["init", "-b", "main"]);
        run_git(&["config", "user.email", "test@onerust.dev"]);
        run_git(&["config", "user.name", "OneRust Test"]);
        std::fs::write(dir.join("shared.txt"), "base\n").unwrap();
        run_git(&["add", "shared.txt"]);
        run_git(&["commit", "-m", "init"]);

        let wt_a = create_session_worktree(&dir, "agent-a").expect("create wt a");
        let wt_b = create_session_worktree(&dir, "agent-b").expect("create wt b");

        std::fs::write(wt_a.join("shared.txt"), "from agent A\n").unwrap();
        std::fs::write(wt_b.join("shared.txt"), "from agent B\n").unwrap();

        // 两个 worktree 与主仓库完全隔离，互不干扰
        assert_eq!(std::fs::read_to_string(dir.join("shared.txt")).unwrap(), "base\n");
        assert_eq!(
            std::fs::read_to_string(wt_a.join("shared.txt")).unwrap(),
            "from agent A\n"
        );
        assert_eq!(
            std::fs::read_to_string(wt_b.join("shared.txt")).unwrap(),
            "from agent B\n"
        );

        remove_session_worktree(&dir, &wt_a).unwrap();
        remove_session_worktree(&dir, &wt_b).unwrap();
        assert!(!wt_a.exists());
        assert!(!wt_b.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
