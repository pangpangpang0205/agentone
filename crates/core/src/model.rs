use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;

/// 支持的 CLI Agent 类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentKind {
    Antigravity,
    ClaudeCode,
    Codex,
    GeminiCli,
    Terminal,
}

impl AgentKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::GeminiCli => "gemini",
            Self::Terminal => "terminal",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "antigravity" => Self::Antigravity,
            "claude" => Self::ClaudeCode,
            "codex" => Self::Codex,
            "gemini" => Self::GeminiCli,
            _ => Self::Terminal,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::GeminiCli => "Gemini CLI",
            Self::Terminal => "Terminal",
        }
    }

    pub fn short_badge(&self) -> &'static str {
        match self {
            Self::Antigravity => "A",
            Self::ClaudeCode => "C",
            Self::Codex => "X",
            Self::GeminiCli => "G",
            Self::Terminal => "$_",
        }
    }

    pub fn default_command(&self) -> &'static str {
        match self {
            Self::Antigravity => "agy",
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::GeminiCli => "gemini",
            Self::Terminal => "/bin/zsh",
        }
    }

    pub fn all() -> &'static [AgentKind] {
        &[
            Self::ClaudeCode,
            Self::Antigravity,
            Self::Codex,
            Self::GeminiCli,
            Self::Terminal,
        ]
    }
}

/// 会话运行状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionStatus {
    Ready,
    Running,
    NeedsAttention,
    Exited,
}

impl SessionStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Running => "Running",
            Self::NeedsAttention => "Attention",
            Self::Exited => "Exited",
        }
    }
}

/// 挂载的本地项目目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub pinned: bool,
    pub collapsed: bool,
    pub sort_order: i64,
    pub created_at: DateTime<Utc>,
}

/// 单个 Agent / Shell 会话元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub project_id: String,
    pub agent: AgentKind,
    pub title: String,
    pub model: Option<String>,
    pub status: SessionStatus,
    pub pinned: bool,
    pub sort_order: i64,
    pub worktree_path: Option<PathBuf>,
    /// 是否为临时会话（纯内存态，不写入 SQLite，退出自动清理）。
    #[serde(default)]
    pub ephemeral: bool,
    /// 临时会话专属的 `/tmp` 沙盒目录路径。
    #[serde(default)]
    pub scratch_dir: Option<PathBuf>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 文件变更类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileChangeKind {
    Modified,
    Added,
    Deleted,
    Untracked,
}

impl FileChangeKind {
    pub fn short_code(&self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Untracked => "?",
        }
    }
}

/// 单个变更文件的增删统计与统一 Diff 文本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub kind: FileChangeKind,
    pub added: usize,
    pub deleted: usize,
    pub unified_diff: String,
}

/// 仓库的实时 Git 状态快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRepoStatus {
    pub project_id: String,
    pub is_git_repo: bool,
    pub branch: String,
    pub dirty: bool,
    pub total_added: usize,
    pub total_deleted: usize,
    pub files: Vec<ChangedFile>,
}

impl GitRepoStatus {
    pub fn not_a_repo(project_id: impl Into<String>) -> Self {
        Self {
            project_id: project_id.into(),
            is_git_repo: false,
            branch: "no-git".to_string(),
            dirty: false,
            total_added: 0,
            total_deleted: 0,
            files: Vec::new(),
        }
    }
}

/// 单次系统硬件遥测采样。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SystemTelemetrySample {
    pub cpu_percent: f32,
    pub mem_used_gb: f64,
    pub mem_total_gb: f64,
    pub timestamp_ms: i64,
}

/// 固定容量（默认 60 秒）的硬件遥测环形缓冲区。
#[derive(Debug, Clone)]
pub struct TelemetryRingBuffer {
    capacity: usize,
    samples: VecDeque<SystemTelemetrySample>,
}

impl TelemetryRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            samples: VecDeque::with_capacity(capacity.max(1)),
        }
    }

    pub fn push(&mut self, sample: SystemTelemetrySample) {
        if self.samples.len() >= self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn latest(&self) -> Option<&SystemTelemetrySample> {
        self.samples.back()
    }

    pub fn samples(&self) -> &VecDeque<SystemTelemetrySample> {
        &self.samples
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

impl Default for TelemetryRingBuffer {
    fn default() -> Self {
        Self::new(60)
    }
}
