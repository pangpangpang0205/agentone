//! 原生 Gemini macOS App 联动桥接（零侵入、零 OAuth 代理、无封号风险）。
//!
//! 通过 macOS LaunchServices / AppleScript 实现：
//! - 探测并唤起本机原生 `Gemini.app`（`com.google.GeminiMacOS`）
//! - 一键打包当前项目路径、Git 状态/Diff 与活跃终端最近输出为结构化 Markdown 上下文
//! - 可选将 Agentone 与 Gemini App 左右贴边分屏（需 macOS 辅助功能权限，无权限时优雅降级）
//! - 按需显式写入项目 `.ai/HANDOFF.md`

use crate::model::GitRepoStatus;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const GEMINI_BUNDLE_ID: &str = "com.google.GeminiMacOS";
pub const GEMINI_APP_NAME: &str = "Gemini";

const MAX_DIFF_CHARS: usize = 6_000;
const MAX_TERMINAL_LINES: usize = 40;
const MAX_TERMINAL_CHARS: usize = 3_500;

/// 上下文交接选项（由用户在联动面板中按需开关）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandoffOptions {
    pub include_git_summary: bool,
    pub include_diff: bool,
    pub include_terminal_tail: bool,
}

impl Default for HandoffOptions {
    fn default() -> Self {
        Self {
            include_git_summary: true,
            include_diff: true,
            include_terminal_tail: true,
        }
    }
}

/// 打包给 Gemini App 的工作区上下文快照。
#[derive(Debug, Clone)]
pub struct HandoffContext {
    pub project_name: String,
    pub project_path: PathBuf,
    pub git_status: Option<GitRepoStatus>,
    pub session_title: Option<String>,
    pub agent_name: Option<String>,
    pub worktree_path: Option<PathBuf>,
    pub terminal_text: Option<String>,
}

/// 左右贴边分屏执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapOutcome {
    Snapped,
    NeedsAccessibilityPermission,
    GeminiNotRunning,
    Failed(String),
}

/// 探测本机是否已安装原生 Gemini macOS 桌面应用。
pub fn is_gemini_app_installed() -> bool {
    if Path::new("/Applications/Gemini.app").exists() {
        return true;
    }
    if let Ok(home) = std::env::var("HOME")
        && Path::new(&home)
            .join("Applications")
            .join("Gemini.app")
            .exists()
    {
        return true;
    }
    Command::new("open")
        .args(["-Ra", GEMINI_APP_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// 唤起或前置本机原生 Gemini App（先按 Bundle ID，失败则回退到应用名）。
pub fn launch_or_focus_gemini_app() -> Result<()> {
    let by_bundle = Command::new("open")
        .args(["-b", GEMINI_BUNDLE_ID])
        .output();

    if let Ok(out) = by_bundle
        && out.status.success()
    {
        return Ok(());
    }

    let by_name = Command::new("open")
        .args(["-a", GEMINI_APP_NAME])
        .output()
        .context("failed to invoke macOS `open` for Gemini.app")?;

    if by_name.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&by_name.stderr);
        anyhow::bail!("无法启动 Gemini.app：{}", stderr.trim());
    }
}

/// 将当前 Agentone 窗口与原生 Gemini App 左右贴边分屏（例如左 50% / 右 50%）。
///
/// 依赖 macOS 辅助功能（Accessibility）权限；若未授权，返回 `NeedsAccessibilityPermission`
/// 而不中断正常流程。
pub fn snap_side_by_side(left_ratio: f32) -> SnapOutcome {
    if let Err(err) = launch_or_focus_gemini_app() {
        return SnapOutcome::Failed(err.to_string());
    }

    let ratio = left_ratio.clamp(0.45, 0.75);
    let pid = std::process::id();

    let script = format!(
        r#"
tell application "Finder"
    set screenBounds to bounds of window of desktop
end tell
set screenW to item 3 of screenBounds
set screenH to item 4 of screenBounds
set topOffset to 25
set usableH to screenH - topOffset
set leftW to round (screenW * {ratio})
set rightW to screenW - leftW

tell application "System Events"
    set selfProc to missing value
    try
        set selfProc to (first process whose unix id is {pid})
    end try
    if selfProc is not missing value then
        if (count of windows of selfProc) > 0 then
            set position of window 1 of selfProc to {{0, topOffset}}
            set size of window 1 of selfProc to {{leftW, usableH}}
        end if
    end if

    set gemProc to missing value
    repeat 4 times
        try
            set gemProc to (first process whose bundle identifier is "{bundle_id}")
        on error
            if exists process "Gemini" then
                set gemProc to process "Gemini"
            end if
        end try
        if gemProc is not missing value then
            if (count of windows of gemProc) > 0 then exit repeat
        end if
        delay 0.15
    end repeat

    if gemProc is missing value then
        return "GEMINI_NOT_RUNNING"
    end if
    if (count of windows of gemProc) is 0 then
        return "GEMINI_NOT_RUNNING"
    end if

    set position of window 1 of gemProc to {{leftW, topOffset}}
    set size of window 1 of gemProc to {{rightW, usableH}}
end tell
return "OK"
"#,
        ratio = ratio,
        pid = pid,
        bundle_id = GEMINI_BUNDLE_ID
    );

    let output = match Command::new("osascript").args(["-e", &script]).output() {
        Ok(o) => o,
        Err(e) => return SnapOutcome::Failed(e.to_string()),
    };

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if stdout == "GEMINI_NOT_RUNNING" {
            SnapOutcome::GeminiNotRunning
        } else {
            SnapOutcome::Snapped
        }
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not allowed assistive access")
            || stderr.contains("-1719")
            || stderr.contains("-25211")
            || stderr.contains("1002")
        {
            SnapOutcome::NeedsAccessibilityPermission
        } else {
            SnapOutcome::Failed(stderr.trim().to_string())
        }
    }
}

/// 组装供 Gemini App 粘贴或读取的结构化 Markdown 上下文。
pub fn build_handoff_markdown(ctx: &HandoffContext, opts: &HandoffOptions) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Agentone 上下文交接 · {}\n\n", ctx.project_name));
    out.push_str(&format!("- **项目路径**：`{}`\n", ctx.project_path.display()));

    if let Some(ref wt) = ctx.worktree_path {
        out.push_str(&format!("- **Worktree 路径**：`{}`\n", wt.display()));
    }

    if let Some(ref sess) = ctx.session_title {
        let agent_part = ctx
            .agent_name
            .as_deref()
            .map(|a| format!("（{a}）"))
            .unwrap_or_default();
        out.push_str(&format!("- **当前会话**：{sess}{agent_part}\n"));
    }

    if opts.include_git_summary
        && let Some(ref git) = ctx.git_status
        && git.is_git_repo
    {
        let dirty_tag = if git.dirty {
            format!(
                "dirty（+{} / -{}，{} 个变更文件）",
                git.total_added,
                git.total_deleted,
                git.files.len()
            )
        } else {
            "clean".to_string()
        };
        out.push_str(&format!("- **Git 分支**：`{}` · {dirty_tag}\n", git.branch));

        if !git.files.is_empty() {
            out.push_str("\n## 变更文件列表\n");
            for f in git.files.iter().take(20) {
                out.push_str(&format!(
                    "- `[{}]` `{}` (+{} / -{})\n",
                    f.kind.short_code(),
                    f.path,
                    f.added,
                    f.deleted
                ));
            }
            if git.files.len() > 20 {
                out.push_str(&format!("- ... 其余 {} 个文件已省略\n", git.files.len() - 20));
            }
        }
    }

    if opts.include_diff
        && let Some(ref git) = ctx.git_status
        && !git.files.is_empty()
    {
        let mut diff_buf = String::new();
        for f in &git.files {
            if f.unified_diff.trim().is_empty() {
                continue;
            }
            let header = format!("### {} ({})\n", f.path, f.kind.short_code());
            if diff_buf.chars().count() + header.chars().count() >= MAX_DIFF_CHARS {
                break;
            }
            diff_buf.push_str(&header);
            diff_buf.push_str("```diff\n");
            let remain = MAX_DIFF_CHARS.saturating_sub(diff_buf.chars().count() + 16);
            let snippet = truncate_chars(&f.unified_diff, remain);
            diff_buf.push_str(snippet);
            if !snippet.ends_with('\n') {
                diff_buf.push('\n');
            }
            diff_buf.push_str("```\n\n");
        }
        if !diff_buf.is_empty() {
            out.push_str("\n## Git Diff 摘要\n\n");
            out.push_str(&diff_buf);
        }
    }

    if opts.include_terminal_tail
        && let Some(ref raw_term) = ctx.terminal_text
    {
        let tail_lines: Vec<&str> = raw_term
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .collect();
        if !tail_lines.is_empty() {
            let start = tail_lines.len().saturating_sub(MAX_TERMINAL_LINES);
            let joined = tail_lines[start..].join("\n");
            let trimmed = truncate_chars_tail(&joined, MAX_TERMINAL_CHARS);
            out.push_str("\n## 当前终端最近输出\n\n```text\n");
            out.push_str(trimmed);
            out.push_str("\n```\n");
        }
    }

    out
}

/// 由用户显式触发：将上下文写入 `<project_path>/.ai/HANDOFF.md`。
pub fn write_project_handoff_file(project_path: &Path, markdown: &str) -> Result<PathBuf> {
    let ai_dir = project_path.join(".ai");
    std::fs::create_dir_all(&ai_dir)
        .with_context(|| format!("failed to create {}", ai_dir.display()))?;
    let target = ai_dir.join("HANDOFF.md");
    std::fs::write(&target, markdown)
        .with_context(|| format!("failed to write {}", target.display()))?;
    Ok(target)
}

fn truncate_chars(s: &str, max_chars: usize) -> &str {
    if s.chars().count() <= max_chars {
        return s;
    }
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

fn truncate_chars_tail(s: &str, max_chars: usize) -> &str {
    let total = s.chars().count();
    if total <= max_chars {
        return s;
    }
    let skip = total - max_chars;
    match s.char_indices().nth(skip) {
        Some((idx, _)) => &s[idx..],
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChangedFile, FileChangeKind};

    #[test]
    fn builds_structured_handoff_markdown_with_all_sections() {
        let ctx = HandoffContext {
            project_name: "agentone".to_string(),
            project_path: PathBuf::from("/Users/test/projects/agentone"),
            git_status: Some(GitRepoStatus {
                project_id: "p1".to_string(),
                is_git_repo: true,
                branch: "main".to_string(),
                dirty: true,
                total_added: 12,
                total_deleted: 3,
                files: vec![ChangedFile {
                    path: "crates/app/src/main.rs".to_string(),
                    kind: FileChangeKind::Modified,
                    added: 12,
                    deleted: 3,
                    unified_diff: "+fn open_gemini() {}\n-fn old() {}".to_string(),
                }],
            }),
            session_title: "排查编译警告".to_string().into(),
            agent_name: Some("Claude Code".to_string()),
            worktree_path: None,
            terminal_text: Some("\n\ncargo check\nFinished dev\n".to_string()),
        };

        let md = build_handoff_markdown(&ctx, &HandoffOptions::default());
        assert!(md.contains("# Agentone 上下文交接 · agentone"));
        assert!(md.contains("/Users/test/projects/agentone"));
        assert!(md.contains("`main` · dirty（+12 / -3，1 个变更文件）"));
        assert!(md.contains("crates/app/src/main.rs"));
        assert!(md.contains("+fn open_gemini() {}"));
        assert!(md.contains("cargo check\nFinished dev"));
    }

    #[test]
    fn respects_disabled_options_and_utf8_truncation() {
        let ctx = HandoffContext {
            project_name: "demo".to_string(),
            project_path: PathBuf::from("/tmp/demo"),
            git_status: None,
            session_title: None,
            agent_name: None,
            worktree_path: None,
            terminal_text: Some("中文输出日志".repeat(1000)),
        };

        let opts = HandoffOptions {
            include_git_summary: false,
            include_diff: false,
            include_terminal_tail: true,
        };
        let md = build_handoff_markdown(&ctx, &opts);
        assert!(!md.contains("## 变更文件列表"));
        assert!(md.contains("## 当前终端最近输出"));
        assert!(md.chars().count() < MAX_TERMINAL_CHARS + 200);
    }
}
