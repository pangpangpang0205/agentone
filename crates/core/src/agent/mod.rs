pub mod status;

use crate::model::AgentKind;
use crate::pty::PtyConfig;
use std::path::PathBuf;

/// 统一的 CLI Agent 适配器抽象（绝不静默修改用户全局配置）。
pub trait AgentAdapter: Send + Sync {
    fn kind(&self) -> AgentKind;
    fn display_name(&self) -> &'static str;
    fn short_badge(&self) -> &'static str;
    fn command(&self) -> &'static str;
    fn default_args(&self) -> Vec<String> {
        Vec::new()
    }
    fn resume_args(&self, _resume_id: &str) -> Vec<String> {
        Vec::new()
    }
    fn default_model(&self) -> Option<&'static str> {
        None
    }

    /// 构造启动该 Agent 的 PTY 配置（通过登录 Shell 解析 PATH，找不到命令时优雅回退到交互式 Shell）。
    fn build_pty_config(
        &self,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
        resume_id: Option<&str>,
        model: Option<&str>,
        extra_env: Vec<(String, String)>,
    ) -> PtyConfig {
        if self.kind() == AgentKind::Terminal {
            let mut cfg = PtyConfig::default_shell(cwd, cols, rows);
            cfg.extra_env = extra_env;
            return cfg;
        }

        let cmd = self.command();
        let mut args = self.default_args();
        if let Some(rid) = resume_id {
            args.extend(self.resume_args(rid));
        }
        if let Some(m) = model
            && !m.is_empty()
        {
            args.push("--model".to_string());
            args.push(m.to_string());
        }

        let joined_args = args
            .iter()
            .map(|a| shell_quote(a))
            .collect::<Vec<_>>()
            .join(" ");
        let exec_stmt = if joined_args.is_empty() {
            format!("exec {cmd}")
        } else {
            format!("exec {cmd} {joined_args}")
        };

        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        PtyConfig {
            program: shell,
            args: vec![
                "-l".to_string(),
                "-c".to_string(),
                format!(
                    "if command -v {cmd} >/dev/null 2>&1; then {exec_stmt}; else echo '[Agentone] 未在 PATH 中找到 {cmd}，已回退到交互式 Shell'; exec $SHELL -l; fi"
                ),
            ],
            cwd,
            cols: cols.max(20),
            rows: rows.max(5),
            extra_env,
        }
    }
}

pub struct AntigravityAdapter;
impl AgentAdapter for AntigravityAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Antigravity
    }
    fn display_name(&self) -> &'static str {
        "Antigravity"
    }
    fn short_badge(&self) -> &'static str {
        "A"
    }
    fn command(&self) -> &'static str {
        "agy"
    }
    fn resume_args(&self, resume_id: &str) -> Vec<String> {
        vec!["--resume".to_string(), resume_id.to_string()]
    }
}

pub struct ClaudeCodeAdapter;
impl AgentAdapter for ClaudeCodeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::ClaudeCode
    }
    fn display_name(&self) -> &'static str {
        "Claude Code"
    }
    fn short_badge(&self) -> &'static str {
        "C"
    }
    fn command(&self) -> &'static str {
        "claude"
    }
    fn resume_args(&self, resume_id: &str) -> Vec<String> {
        vec!["--resume".to_string(), resume_id.to_string()]
    }
}

pub struct CodexAdapter;
impl AgentAdapter for CodexAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Codex
    }
    fn display_name(&self) -> &'static str {
        "Codex"
    }
    fn short_badge(&self) -> &'static str {
        "X"
    }
    fn command(&self) -> &'static str {
        "codex"
    }
    fn resume_args(&self, resume_id: &str) -> Vec<String> {
        vec!["resume".to_string(), resume_id.to_string()]
    }
}

pub struct GeminiCliAdapter;
impl AgentAdapter for GeminiCliAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::GeminiCli
    }
    fn display_name(&self) -> &'static str {
        "Gemini CLI"
    }
    fn short_badge(&self) -> &'static str {
        "G"
    }
    fn command(&self) -> &'static str {
        "gemini"
    }
    fn resume_args(&self, resume_id: &str) -> Vec<String> {
        vec!["--resume".to_string(), resume_id.to_string()]
    }
}

pub struct TerminalAdapter;
impl AgentAdapter for TerminalAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Terminal
    }
    fn display_name(&self) -> &'static str {
        "Terminal"
    }
    fn short_badge(&self) -> &'static str {
        "$_"
    }
    fn command(&self) -> &'static str {
        "/bin/zsh"
    }
}

/// 内置 AgentAdapter 注册表。
pub struct AgentRegistry {
    adapters: Vec<Box<dyn AgentAdapter>>,
}

impl AgentRegistry {
    pub fn with_builtins() -> Self {
        Self {
            adapters: vec![
                Box::new(ClaudeCodeAdapter),
                Box::new(AntigravityAdapter),
                Box::new(CodexAdapter),
                Box::new(GeminiCliAdapter),
                Box::new(TerminalAdapter),
            ],
        }
    }

    pub fn get(&self, kind: AgentKind) -> &dyn AgentAdapter {
        self.adapters
            .iter()
            .find(|a| a.kind() == kind)
            .map(Box::as_ref)
            .unwrap_or(&TerminalAdapter)
    }

    pub fn all(&self) -> &[Box<dyn AgentAdapter>] {
        &self.adapters
    }
}

impl Default for AgentRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_all_builtin_adapters_and_resume_args() {
        let reg = AgentRegistry::with_builtins();
        assert_eq!(reg.all().len(), 5);

        let claude = reg.get(AgentKind::ClaudeCode);
        assert_eq!(claude.command(), "claude");
        assert_eq!(claude.resume_args("abc-123"), vec!["--resume", "abc-123"]);

        let cfg = claude.build_pty_config(
            PathBuf::from("/tmp"),
            100,
            30,
            Some("sess-1"),
            None,
            Vec::new(),
        );
        assert!(cfg.args.last().unwrap().contains("claude --resume sess-1"));
    }
}
