use crate::model::SessionStatus;
use std::collections::HashSet;
use std::process::Command;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

/// 三层渐进式状态检测输入信号（零侵入，绝不修改外部 CLI 全局配置）。
#[derive(Debug, Clone, Copy)]
pub struct SessionActivityProbe {
    pub pty_alive: bool,
    pub root_pid: Option<u32>,
    pub last_output_ms: i64,
    pub now_ms: i64,
    /// 可选：只读日志监听器检测到的近期事件时间戳。
    pub log_event_ms: Option<i64>,
}

/// 状态机配置阈值。
pub const OUTPUT_ACTIVE_WINDOW_MS: i64 = 1_500;
/// 已处于 Running 状态时的非对称保持窗口（过滤模型思考停顿导致的 Running <-> Ready 来回抖动）。
pub const RUNNING_HOLD_WINDOW_MS: i64 = 3_500;
/// 仅凭子进程存在触发 Ready -> Running 所需的连续命中次数（过滤 git status 等瞬态子进程）。
pub const BUSY_CHILD_CONFIRM_HITS: u8 = 2;
/// 连续运行达到该时长后转入 Ready，才视为真实「任务执行完成」（过滤启动横幅、输入回显、状态栏刷新等短时抖动）。
pub const MIN_TASK_RUN_DURATION_MS: i64 = 6_000;
/// 会话刚启动/恢复时的静默保护期，期间不触发完成提示音。
pub const SESSION_STARTUP_GRACE_MS: i64 = 5_000;
/// 同一会话两次声音提示之间的最小冷却间隔。
pub const NOTIFICATION_COOLDOWN_MS: i64 = 8_000;

/// 触发柔和声音/红点提醒的业务原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationReason {
    /// 真实长任务执行完成。
    TaskCompleted,
    /// 终端停在确认/授权/输入提示，需要人工介入。
    NeedsAttention,
}

/// 基于 PTY 活跃度 + 子进程树启发式计算当前 SessionStatus。
pub fn evaluate_session_status(
    probe: SessionActivityProbe,
    active_parent_pids: &HashSet<u32>,
) -> SessionStatus {
    if !probe.pty_alive {
        return SessionStatus::Exited;
    }

    // 第 1 层：只读日志事件（若存在且在活跃窗口内）
    if let Some(log_ms) = probe.log_event_ms
        && probe.now_ms.saturating_sub(log_ms) <= OUTPUT_ACTIVE_WINDOW_MS
    {
        return SessionStatus::Running;
    }

    // 第 2 层：PTY 1.5s 输出活跃度 + 孙子进程树检测（零侵入兜底）
    let recent_output = probe.now_ms.saturating_sub(probe.last_output_ms) <= OUTPUT_ACTIVE_WINDOW_MS;
    let has_busy_child = probe
        .root_pid
        .is_some_and(|pid| active_parent_pids.contains(&pid));

    if recent_output || has_busy_child {
        SessionStatus::Running
    } else {
        SessionStatus::Ready
    }
}

/// 带非对称迟滞（Hysteresis）与瞬态子进程防抖的会话状态评估：
/// - Ready -> Running：要求实质输出、日志事件，或子进程连续 2 次扫描存活；
/// - Running -> Ready：在最后一次活跃信号后额外保持 `RUNNING_HOLD_WINDOW_MS`（3.5s），
///   避免模型思考停顿或状态栏微刷新引起 Running / Ready 来回跳动。
pub fn evaluate_session_status_with_hysteresis(
    prev_status: SessionStatus,
    probe: SessionActivityProbe,
    active_parent_pids: &HashSet<u32>,
    consecutive_busy_child_hits: &mut u8,
    last_running_signal_ms: &mut i64,
) -> SessionStatus {
    if !probe.pty_alive {
        *consecutive_busy_child_hits = 0;
        *last_running_signal_ms = 0;
        return SessionStatus::Exited;
    }

    let raw_busy_child = probe
        .root_pid
        .is_some_and(|pid| active_parent_pids.contains(&pid));
    if raw_busy_child {
        *consecutive_busy_child_hits = consecutive_busy_child_hits.saturating_add(1);
    } else {
        *consecutive_busy_child_hits = 0;
    }

    let recent_log = probe
        .log_event_ms
        .is_some_and(|ms| probe.now_ms.saturating_sub(ms) <= OUTPUT_ACTIVE_WINDOW_MS);
    let recent_output = probe.now_ms.saturating_sub(probe.last_output_ms) <= OUTPUT_ACTIVE_WINDOW_MS;
    let confirmed_busy_child = *consecutive_busy_child_hits >= BUSY_CHILD_CONFIRM_HITS
        || (prev_status == SessionStatus::Running && raw_busy_child);

    if recent_log || recent_output || confirmed_busy_child {
        *last_running_signal_ms = probe.now_ms;
        return SessionStatus::Running;
    }

    if prev_status == SessionStatus::Running
        && *last_running_signal_ms > 0
        && probe.now_ms.saturating_sub(*last_running_signal_ms) <= RUNNING_HOLD_WINDOW_MS
    {
        return SessionStatus::Running;
    }

    SessionStatus::Ready
}

/// 基于终端末尾可视文本检测是否停在「需要人工介入」（权限确认、安全提示、Y/N 交互等）。
/// 仅应在会话已静默（非 Running）时调用，且明确排除运行中常驻的 `esc to cancel`。
pub fn detect_needs_attention(visible_text: &str) -> bool {
    let tail_lines: Vec<String> = visible_text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev()
        .take(12)
        .map(|l| l.to_ascii_lowercase())
        .collect();

    if tail_lines.is_empty() {
        return false;
    }

    let joined = tail_lines.join("\n");

    const PATTERNS: &[&str] = &[
        "enter to confirm",
        "do you want to proceed",
        "do you want to run",
        "do you want to allow",
        "do you want to edit",
        "do you want to create",
        "yes, i trust",
        "allow once",
        "allow always",
        "approve command",
        "requires approval",
        "waiting for approval",
        "waiting for user",
        "needs your input",
        "need your input",
        "press enter to continue",
        "[y/n]",
        "(y/n)",
        "[yes/no]",
        "请确认",
        "需要确认",
        "是否继续",
        "是否允许",
    ];

    if PATTERNS.iter().any(|p| joined.contains(p)) {
        return true;
    }

    // 组合模式：同时出现 approve 与 reject/deny 时视为权限审批菜单
    joined.contains("approve") && (joined.contains("reject") || joined.contains("deny"))
}

/// 在后台线程中扫描一次系统进程表，返回拥有活跃子进程的父 PID 集合。
pub fn collect_parents_with_children(sys: &mut System) -> HashSet<u32> {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    let mut parents = HashSet::new();
    for proc_info in sys.processes().values() {
        if let Some(parent) = proc_info.parent() {
            parents.insert(parent.as_u32());
        }
    }
    parents
}

/// 创建专用于进程树检测的轻量 System 实例。
pub fn new_process_scanner() -> Option<System> {
    System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()))
        .ok()
}

/// 在后台线程异步播放柔和的 macOS 原生提示音（低音量、不刺耳，绝不阻塞 UI 主线程）。
pub fn play_soft_notification_sound(reason: NotificationReason) {
    let (sound_path, volume) = match reason {
        // Tink 轻柔清脆，0.22 音量作为任务完成提示
        NotificationReason::TaskCompleted => ("/System/Library/Sounds/Tink.aiff", "0.22"),
        // Purr 温和圆润，0.26 音量作为人工介入轻提醒
        NotificationReason::NeedsAttention => ("/System/Library/Sounds/Purr.aiff", "0.26"),
    };
    let _ = std::thread::Builder::new()
        .name("macos-sound".to_string())
        .spawn(move || {
            let _ = Command::new("/usr/bin/afplay")
                .args(["-v", volume, sound_path])
                .output();
        });
}

/// 生成默认会话名称（不再使用 `#1` / `#2` 编号；首条提问发出后会自动提炼主题覆盖）。
pub fn default_session_title(
    agent: crate::model::AgentKind,
    project_name: &str,
    use_worktree: bool,
) -> String {
    if agent == crate::model::AgentKind::Terminal {
        if use_worktree {
            return "独立工作树终端".to_string();
        }
        if !project_name.trim().is_empty() {
            return format!("终端 · {}", project_name.trim());
        }
        return "交互终端".to_string();
    }
    if use_worktree {
        "独立分支会话".to_string()
    } else {
        "新会话".to_string()
    }
}

/// 生成临时会话默认名称（首条提问发出后同样支持自动提炼语义标题）。
pub fn default_ephemeral_session_title(agent: crate::model::AgentKind) -> String {
    if agent == crate::model::AgentKind::Terminal {
        "临时终端".to_string()
    } else {
        "临时会话".to_string()
    }
}

/// 判断当前会话标题是否仍为默认占位名（若是，则在检测到首条用户提问时自动提炼命名；
/// 一旦用户手动重命名，将不再被自动覆盖）。
pub fn is_auto_replaceable_title(title: &str) -> bool {
    let t = title.trim();
    if matches!(
        t,
        "" | "新会话"
            | "独立分支会话"
            | "独立工作树终端"
            | "交互终端"
            | "zsh 主终端"
            | "临时会话"
            | "临时终端"
    ) {
        return true;
    }
    if t.starts_with("终端 · ") {
        return true;
    }
    // 兼容旧版 `#1` / `#2` 命名，发送新任务后自动升级为语义化标题
    for prefix in [
        "Antigravity #",
        "Claude Code #",
        "Codex #",
        "Gemini CLI #",
        "Terminal #",
    ] {
        if let Some(rest) = t.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

/// 从终端可视文本中自动提取用户的首条有效提问作为语义化会话标题（零侵入，纯本地只读）。
pub fn infer_session_title_from_terminal(visible_text: &str) -> Option<String> {
    const NOISE_PREFIXES: &[&str] = &[
        "auto mode:",
        "no, exit",
        "yes, i trust",
        "esc to cancel",
        "enter to confirm",
        "press enter",
        "type your message",
        "ask anything",
        "send a message",
        "try \"",
        "/",
    ];

    for raw_line in visible_text.lines() {
        let trimmed = raw_line.trim();
        let candidate = trimmed
            .strip_prefix("❯ ")
            .or_else(|| trimmed.strip_prefix("> "))
            .or_else(|| trimmed.strip_prefix("› "));
        let Some(content) = candidate else {
            continue;
        };
        let cleaned: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.chars().count() < 2 {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        if NOISE_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            continue;
        }
        if lower.contains("ctrl+o to expand")
            || lower.contains("shift+tab to cycle")
            || lower.contains("media(s) attached")
        {
            continue;
        }
        if !cleaned
            .chars()
            .any(|c| c.is_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&c))
        {
            continue;
        }

        let max_chars = 18usize;
        let char_count = cleaned.chars().count();
        let title = if char_count > max_chars {
            let mut s: String = cleaned.chars().take(max_chars).collect();
            s.push('…');
            s
        } else {
            cleaned
        };
        return Some(title);
    }
    None
}

/// 供单元测试检查单个 Pid 包装的辅助方法。
pub fn pid_as_u32(pid: Pid) -> u32 {
    pid.as_u32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_transitions_cover_exited_running_and_ready() {
        let parents = HashSet::new();
        // 已退出
        assert_eq!(
            evaluate_session_status(
                SessionActivityProbe {
                    pty_alive: false,
                    root_pid: Some(100),
                    last_output_ms: 1000,
                    now_ms: 1100,
                    log_event_ms: None,
                },
                &parents
            ),
            SessionStatus::Exited
        );

        // 1.5s 内有输出 -> Running
        assert_eq!(
            evaluate_session_status(
                SessionActivityProbe {
                    pty_alive: true,
                    root_pid: Some(100),
                    last_output_ms: 1000,
                    now_ms: 2000,
                    log_event_ms: None,
                },
                &parents
            ),
            SessionStatus::Running
        );

        // 超过 1.5s 且无活跃子进程 -> Ready
        assert_eq!(
            evaluate_session_status(
                SessionActivityProbe {
                    pty_alive: true,
                    root_pid: Some(100),
                    last_output_ms: 1000,
                    now_ms: 4000,
                    log_event_ms: None,
                },
                &parents
            ),
            SessionStatus::Ready
        );

        // 虽静默但存在活跃孙子进程 -> Running
        let mut busy_parents = HashSet::new();
        busy_parents.insert(100);
        assert_eq!(
            evaluate_session_status(
                SessionActivityProbe {
                    pty_alive: true,
                    root_pid: Some(100),
                    last_output_ms: 1000,
                    now_ms: 5000,
                    log_event_ms: None,
                },
                &busy_parents
            ),
            SessionStatus::Running
        );
    }

    #[test]
    fn hysteresis_prevents_running_ready_flapping() {
        let empty = HashSet::new();
        let mut busy = HashSet::new();
        busy.insert(42);

        let mut child_hits = 0u8;
        let mut last_sig = 0i64;

        // 瞬态子进程单次出现不应立刻将 Ready 拉到 Running
        let st1 = evaluate_session_status_with_hysteresis(
            SessionStatus::Ready,
            SessionActivityProbe {
                pty_alive: true,
                root_pid: Some(42),
                last_output_ms: 0,
                now_ms: 10_000,
                log_event_ms: None,
            },
            &busy,
            &mut child_hits,
            &mut last_sig,
        );
        assert_eq!(st1, SessionStatus::Ready);
        assert_eq!(child_hits, 1);

        // 连续第二次命中子进程 -> 确认为 Running
        let st2 = evaluate_session_status_with_hysteresis(
            st1,
            SessionActivityProbe {
                pty_alive: true,
                root_pid: Some(42),
                last_output_ms: 0,
                now_ms: 10_600,
                log_event_ms: None,
            },
            &busy,
            &mut child_hits,
            &mut last_sig,
        );
        assert_eq!(st2, SessionStatus::Running);

        // 子进程短暂结束 2.5s 内仍保持 Running（防止思考停顿抖动）
        let st3 = evaluate_session_status_with_hysteresis(
            st2,
            SessionActivityProbe {
                pty_alive: true,
                root_pid: Some(42),
                last_output_ms: 0,
                now_ms: 13_100,
                log_event_ms: None,
            },
            &empty,
            &mut child_hits,
            &mut last_sig,
        );
        assert_eq!(st3, SessionStatus::Running);

        // 超过 3.5s 保持窗口且无新输出 -> 平滑回到 Ready
        let st4 = evaluate_session_status_with_hysteresis(
            st3,
            SessionActivityProbe {
                pty_alive: true,
                root_pid: Some(42),
                last_output_ms: 0,
                now_ms: 14_500,
                log_event_ms: None,
            },
            &empty,
            &mut child_hits,
            &mut last_sig,
        );
        assert_eq!(st4, SessionStatus::Ready);
    }

    #[test]
    fn detects_human_intervention_without_false_positives() {
        // 正常 Antigravity / shell 底部提示不应误报
        assert!(!detect_needs_attention(
            "Antigravity CLI 1.5.20\n> \nesc to cancel   auto · Gemini 4 Neon · medium"
        ));
        assert!(!detect_needs_attention("dev@mac agentone % "));

        // Claude Code 权限确认与常见 Y/N 审批应准确识别
        assert!(detect_needs_attention(
            "> No, exit\n  Yes, I trust this folder\nEnter to confirm · Esc to cancel"
        ));
        assert!(detect_needs_attention(
            "Do you want to proceed with editing Cargo.toml? [y/N]"
        ));
        assert!(detect_needs_attention(
            "Command requires approval: Approve / Reject"
        ));
    }

    #[test]
    fn infers_semantic_session_title_and_avoids_numbered_defaults() {
        assert_eq!(
            default_session_title(crate::model::AgentKind::Antigravity, "agentone", false),
            "新会话"
        );
        assert_eq!(
            default_session_title(crate::model::AgentKind::ClaudeCode, "agentone", true),
            "独立分支会话"
        );
        assert_eq!(
            default_session_title(crate::model::AgentKind::Terminal, "agentone", false),
            "终端 · agentone"
        );
        assert!(is_auto_replaceable_title("新会话"));
        assert!(is_auto_replaceable_title("Antigravity #2"));
        assert!(!is_auto_replaceable_title("重构顶部遥测栏"));

        let sample = "\
Antigravity CLI 1.5.21
> Auto mode: edits & safe commands auto-approved (shift+tab to cycle)
> 这里的上下键不能换个箭头
  ▶ 1 image(s) (47 KB) (ctrl+o to expand)
";
        assert_eq!(
            infer_session_title_from_terminal(sample).as_deref(),
            Some("这里的上下键不能换个箭头")
        );

        assert_eq!(
            default_ephemeral_session_title(crate::model::AgentKind::ClaudeCode),
            "临时会话"
        );
        assert_eq!(
            default_ephemeral_session_title(crate::model::AgentKind::Terminal),
            "临时终端"
        );
        assert!(is_auto_replaceable_title("临时会话"));
        assert!(is_auto_replaceable_title("临时终端"));
    }
}
