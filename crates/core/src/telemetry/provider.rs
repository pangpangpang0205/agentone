use crate::model::AgentKind;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// 单个会话或全局聚合的只读遥测快照（无数据源时对应字段为 None，优雅降级为 --）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageTelemetrySnapshot {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub total_tokens: Option<u64>,
    pub estimated_cost_usd: Option<f64>,
    pub tokens_per_sec: Option<f32>,
    pub window_5h_pct: Option<u8>,
    pub window_5h_reset: Option<String>,
    pub window_7d_pct: Option<u8>,
    pub window_7d_reset: Option<String>,
}

impl UsageTelemetrySnapshot {
    pub fn format_tokens(&self) -> String {
        match self.total_tokens {
            Some(t) if t >= 1_000_000 => format!("{:.2}M", t as f64 / 1_000_000.0),
            Some(t) if t >= 1_000 => format!("{:.0}k", t as f64 / 1_000.0),
            Some(t) => format!("{t}"),
            None => "--".to_string(),
        }
    }

    pub fn format_cost(&self) -> String {
        match self.estimated_cost_usd {
            Some(c) => format!("${c:.2}"),
            None => "--".to_string(),
        }
    }

    pub fn format_speed(&self) -> String {
        match self.tokens_per_sec {
            Some(s) if s >= 0.5 => format!("{s:.1} t/s"),
            _ => "-- t/s".to_string(),
        }
    }

    pub fn format_quota(&self) -> String {
        let q5 = self
            .window_5h_pct
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "--".to_string());
        let q7 = self
            .window_7d_pct
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "--".to_string());
        format!("5h {q5} · 7d {q7}")
    }

    /// 用另一个快照中的非空字段补全当前快照（优先保留已有值）。
    pub fn merge_fallback(&mut self, other: &UsageTelemetrySnapshot) {
        if self.model.is_none() {
            self.model = other.model.clone();
        }
        if self.effort.is_none() {
            self.effort = other.effort.clone();
        }
        if self.total_tokens.is_none() {
            self.total_tokens = other.total_tokens;
        }
        if self.estimated_cost_usd.is_none() {
            self.estimated_cost_usd = other.estimated_cost_usd;
        }
        if self.tokens_per_sec.is_none() {
            self.tokens_per_sec = other.tokens_per_sec;
        }
        if self.window_5h_pct.is_none() {
            self.window_5h_pct = other.window_5h_pct;
        }
        if self.window_5h_reset.is_none() {
            self.window_5h_reset = other.window_5h_reset.clone();
        }
        if self.window_7d_pct.is_none() {
            self.window_7d_pct = other.window_7d_pct;
        }
        if self.window_7d_reset.is_none() {
            self.window_7d_reset = other.window_7d_reset.clone();
        }
    }
}

/// 从活跃终端的可视文本中只读解析真实模型、推理强度与 5h / 7d 窗口额度（适配 Antigravity CLI 等）。
pub fn parse_usage_from_terminal_text(
    screen_text: &str,
    live_tps: Option<f32>,
) -> UsageTelemetrySnapshot {
    let mut snap = UsageTelemetrySnapshot {
        tokens_per_sec: live_tps.filter(|&v| v >= 0.5),
        ..UsageTelemetrySnapshot::default()
    };

    for raw_line in screen_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        // 1. 解析 Antigravity CLI 形式：`Model: Gemini 4 Neon/medium/auto`
        if let Some(rest) = line.strip_prefix("Model:") {
            let parts: Vec<&str> = rest.trim().split('/').collect();
            if let Some(name) = parts.first() {
                let slug = normalize_model_slug(name);
                if !slug.is_empty() {
                    snap.model = Some(slug);
                }
            }
            if let Some(eff) = parts.get(1) {
                let e = eff.trim().to_ascii_uppercase();
                if !e.is_empty() {
                    snap.effort = Some(e);
                }
            }
        }

        // 2. 解析欢迎页或底栏形式：`Gemini 4 Neon (Medium)` / `Gemini 4 Neon (XHigh)`
        if snap.model.is_none()
            && (line.starts_with("Gemini ") || line.starts_with("Claude "))
            && let Some((left, right)) = line.split_once('(')
            && let Some(eff) = right.split(')').next()
        {
            let slug = normalize_model_slug(left);
            if !slug.is_empty() {
                snap.model = Some(slug);
                let e = eff.trim().to_ascii_uppercase();
                if !e.is_empty() && e.len() <= 10 {
                    snap.effort = Some(e);
                }
            }
        }

        // 3. 解析 Antigravity 底栏 `auto · Gemini 4 Neon · xhigh`
        if line.contains(" · ") {
            let segs: Vec<&str> = line.split(" · ").map(str::trim).collect();
            if segs.len() >= 3
                && (segs[1].starts_with("Gemini") || segs[1].starts_with("Claude"))
            {
                let slug = normalize_model_slug(segs[1]);
                if !slug.is_empty() {
                    snap.model = Some(slug);
                }
                let e = segs[2].to_ascii_uppercase();
                if !e.is_empty() && e.len() <= 10 {
                    snap.effort = Some(e);
                }
            }
        }

        // 4. 解析 Limit 行：`Limit: 3p-5h:░░░░ 0% | 3p-weekly:░░ 2% | gemini-5h:░░░░ 4% 4h53m | gemini-weekly:▓▓▓ 67% 4d17h | 1.0M Ctx:12%`
        if line.contains("Limit:") || line.contains("gemini-5h:") || line.contains("3p-5h:") {
            if let Some(pct) = extract_pct_after_label(line, "gemini-5h:")
                .or_else(|| extract_pct_after_label(line, "3p-5h:"))
            {
                snap.window_5h_pct = Some(pct);
            }
            if let Some(reset) = extract_reset_after_label(line, "gemini-5h:")
                .or_else(|| extract_reset_after_label(line, "3p-5h:"))
            {
                snap.window_5h_reset = Some(reset);
            }
            if let Some(pct) = extract_pct_after_label(line, "gemini-weekly:")
                .or_else(|| extract_pct_after_label(line, "3p-weekly:"))
            {
                snap.window_7d_pct = Some(pct);
            }
            if let Some(reset) = extract_reset_after_label(line, "gemini-weekly:")
                .or_else(|| extract_reset_after_label(line, "3p-weekly:"))
            {
                snap.window_7d_reset = Some(reset);
            }
        }

        // 5. 解析终端中的 Context 占用（如 `1.0M Ctx:12%` / `200k Ctx:35%`）
        if line.contains("Ctx:")
            && let Some(ctx_tokens) = extract_ctx_tokens(line)
        {
            snap.total_tokens = Some(ctx_tokens);
        }

        // 6. 解析终端中直接展示的费用（如 `· $0.53` / `Cost: $1.24`）
        if line.contains('$')
            && let Some(cost) = extract_usd_cost(line)
        {
            snap.estimated_cost_usd = Some(cost);
        }
    }

    snap
}

/// 从 `1.0M Ctx:12%` / `200k Ctx:35%` 中解析当前 Context Token 数（0% 返回 None，留给日志统计补全）。
fn extract_ctx_tokens(line: &str) -> Option<u64> {
    let ctx_idx = line.find("Ctx:")?;
    let pct = extract_pct_after_label(&line[ctx_idx..], "Ctx:")?;
    if pct == 0 {
        return None;
    }
    let before = line[..ctx_idx].trim_end();
    let cap_token = before.split([' ', '|']).next_back()?.trim();
    let capacity = parse_token_capacity(cap_token)?;
    Some(((capacity as f64) * (pct as f64 / 100.0)).round() as u64)
}

fn parse_token_capacity(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let last = s.chars().last()?;
    let (num_part, mult) = match last {
        'M' | 'm' => (&s[..s.len() - 1], 1_000_000.0),
        'K' | 'k' => (&s[..s.len() - 1], 1_000.0),
        _ => (s, 1.0),
    };
    let val = num_part.parse::<f64>().ok()?;
    if val <= 0.0 {
        return None;
    }
    Some((val * mult).round() as u64)
}

/// 从状态栏中提取美元费用（例如 `· $0.53`、`Cost: $1.24`），过滤掉 `$0` 之外的普通 shell 变量。
fn extract_usd_cost(line: &str) -> Option<f64> {
    for (idx, _) in line.match_indices('$') {
        let rest = &line[idx + 1..];
        let mut buf = String::new();
        let mut has_dot = false;
        for ch in rest.chars() {
            if ch.is_ascii_digit() {
                buf.push(ch);
            } else if ch == '.' && !has_dot {
                has_dot = true;
                buf.push(ch);
            } else {
                break;
            }
        }
        // 要求包含小数点（如 $0.53），避免误匹配 shell 提示符或环境变量
        if has_dot
            && buf.len() >= 3
            && let Ok(v) = buf.parse::<f64>()
            && (0.0..10_000.0).contains(&v)
        {
            return Some(v);
        }
    }
    None
}

fn normalize_model_slug(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

/// 在标签后跳过进度条块字符（░▒▓█）与空白，提取紧跟的百分比整数（0..=100）。
fn extract_pct_after_label(line: &str, label: &str) -> Option<u8> {
    let idx = line.find(label)?;
    let rest = &line[idx + label.len()..];
    let segment = rest.split('|').next().unwrap_or(rest);
    let mut digits = String::new();
    let mut seen_digit = false;
    for ch in segment.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            seen_digit = true;
        } else if ch == '%' && seen_digit {
            return digits.parse::<u8>().ok().map(|v| v.min(100));
        } else if seen_digit && !ch.is_whitespace() {
            break;
        }
    }
    None
}

/// 在标签后的 `%` 之后提取紧凑倒计时文本（如 `<1m`、`45m`、`4h53m`、`4d17h`）。
fn extract_reset_after_label(line: &str, label: &str) -> Option<String> {
    let idx = line.find(label)?;
    let rest = &line[idx + label.len()..];
    let segment = rest.split('|').next().unwrap_or(rest);
    let pct_pos = segment.find('%')?;
    let after_pct = segment[pct_pos + 1..].trim();
    if after_pct.is_empty() {
        return None;
    }
    let token = after_pct
        .split_whitespace()
        .next()?
        .trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | ',' | ';'));
    if is_compact_countdown(token) {
        Some(token.to_string())
    } else {
        None
    }
}

fn is_compact_countdown(token: &str) -> bool {
    if token == "<1m" {
        return true;
    }
    if token.is_empty() || token.len() > 16 {
        return false;
    }
    let mut has_digit = false;
    let mut has_unit = false;
    for ch in token.chars() {
        if ch.is_ascii_digit() {
            has_digit = true;
        } else if matches!(ch, 'd' | 'h' | 'm') && has_digit {
            has_unit = true;
        } else {
            return false;
        }
    }
    has_digit && has_unit && token.chars().last().is_some_and(|c| matches!(c, 'd' | 'h' | 'm'))
}

/// 可插拔只读遥测提供者接口（只读解析本地会话日志，绝不修改外部认证或配置文件）。
pub trait TelemetryProvider: Send + Sync {
    fn supports(&self, agent: AgentKind) -> bool;
    fn read_usage(&self, project_path: &Path) -> Option<UsageTelemetrySnapshot>;
}

#[derive(Debug, Clone)]
struct CachedJsonlFile {
    path: PathBuf,
    modified: SystemTime,
    len: u64,
    snapshot: Option<UsageTelemetrySnapshot>,
}

/// 只读解析 Claude Code 本地会话 JSONL 日志（`~/.claude/projects/`）中的 usage 字段（带 mtime/size 缓存）。
pub struct ClaudeLocalLogProvider {
    base_dir: PathBuf,
    file_cache: Mutex<Option<CachedJsonlFile>>,
}

impl ClaudeLocalLogProvider {
    pub fn default_readonly() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        Self {
            base_dir: home.join(".claude").join("projects"),
            file_cache: Mutex::new(None),
        }
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            file_cache: Mutex::new(None),
        }
    }
}

impl TelemetryProvider for ClaudeLocalLogProvider {
    fn supports(&self, agent: AgentKind) -> bool {
        agent == AgentKind::ClaudeCode
    }

    fn read_usage(&self, project_path: &Path) -> Option<UsageTelemetrySnapshot> {
        if !self.base_dir.is_dir() {
            return None;
        }
        let encoded = project_path.to_string_lossy().replace('/', "-");
        let search_dir = self.base_dir.join(&encoded);
        if !search_dir.is_dir() {
            return None;
        }

        let (latest_jsonl, modified, len) = std::fs::read_dir(&search_dir)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
                    return None;
                }
                let meta = std::fs::metadata(&p).ok()?;
                let modified = meta.modified().ok()?;
                Some((p, modified, meta.len()))
            })
            .max_by_key(|(_, modified, _)| *modified)?;

        if let Ok(cache) = self.file_cache.lock()
            && let Some(ref entry) = *cache
            && entry.path == latest_jsonl
            && entry.modified == modified
            && entry.len == len
        {
            return entry.snapshot.clone();
        }

        let text = std::fs::read_to_string(&latest_jsonl).ok()?;
        let parsed = parse_usage_from_jsonl(&text);
        if let Ok(mut cache) = self.file_cache.lock() {
            *cache = Some(CachedJsonlFile {
                path: latest_jsonl,
                modified,
                len,
                snapshot: parsed.clone(),
            });
        }
        parsed
    }
}

/// 从 JSONL 文本中只读累计 `usage`（input_tokens / output_tokens）与最近 model 名称。
pub fn parse_usage_from_jsonl(content: &str) -> Option<UsageTelemetrySnapshot> {
    let mut total_input = 0u64;
    let mut total_output = 0u64;
    let mut last_model: Option<String> = None;
    let mut found_any = false;

    for line in content.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let msg = v.get("message").unwrap_or(&v);
        if let Some(m) = msg.get("model").and_then(Value::as_str) {
            last_model = Some(m.to_string());
        }
        if let Some(usage) = msg.get("usage") {
            let inp = usage
                .get("input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                + usage
                    .get("cache_read_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
            let out = usage
                .get("output_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if inp > 0 || out > 0 {
                total_input += inp;
                total_output += out;
                found_any = true;
            }
        }
    }

    if !found_any {
        return None;
    }

    let total_tokens = total_input + total_output;
    let est_cost = (total_input as f64 * 3.0 + total_output as f64 * 15.0) / 1_000_000.0;

    Some(UsageTelemetrySnapshot {
        model: last_model,
        effort: None,
        total_tokens: Some(total_tokens),
        estimated_cost_usd: Some(est_cost),
        tokens_per_sec: None,
        window_5h_pct: None,
        window_5h_reset: None,
        window_7d_pct: None,
        window_7d_reset: None,
    })
}

/// 单个额度窗口（5h 或 weekly）的已用百分比与重置时间戳。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaWindowInfo {
    pub used_pct: u8,
    pub reset_at: Option<DateTime<Utc>>,
}

/// 从 `agy -p "/usage" --output-format json` 解析出的模型组额度快照。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AntigravityQuotaSnapshot {
    pub gemini_5h: Option<QuotaWindowInfo>,
    pub gemini_weekly: Option<QuotaWindowInfo>,
    pub third_party_5h: Option<QuotaWindowInfo>,
    pub third_party_weekly: Option<QuotaWindowInfo>,
}

impl AntigravityQuotaSnapshot {
    /// 将额度百分比与按 `now` 实时计算的重置倒计时补全到目标快照的空字段中。
    pub fn apply_to(&self, target: &mut UsageTelemetrySnapshot, now: DateTime<Utc>) {
        let prefer_3p = target.model.as_deref().is_some_and(|m| {
            let lower = m.to_ascii_lowercase();
            lower.contains("claude")
                || lower.contains("sonnet")
                || lower.contains("opus")
                || lower.contains("gpt")
        });

        let (w5, w7) = if prefer_3p {
            (
                self.third_party_5h.as_ref().or(self.gemini_5h.as_ref()),
                self.third_party_weekly
                    .as_ref()
                    .or(self.gemini_weekly.as_ref()),
            )
        } else {
            (
                self.gemini_5h.as_ref().or(self.third_party_5h.as_ref()),
                self.gemini_weekly
                    .as_ref()
                    .or(self.third_party_weekly.as_ref()),
            )
        };

        if let Some(info) = w5 {
            if target.window_5h_pct.is_none() {
                target.window_5h_pct = Some(info.used_pct);
            }
            if target.window_5h_reset.is_none() {
                target.window_5h_reset = info
                    .reset_at
                    .and_then(|dt| format_reset_countdown(dt, now));
            }
        }
        if let Some(info) = w7 {
            if target.window_7d_pct.is_none() {
                target.window_7d_pct = Some(info.used_pct);
            }
            if target.window_7d_reset.is_none() {
                target.window_7d_reset = info
                    .reset_at
                    .and_then(|dt| format_reset_countdown(dt, now));
            }
        }
    }

    fn has_expired(&self, now: DateTime<Utc>) -> bool {
        [
            &self.gemini_5h,
            &self.gemini_weekly,
            &self.third_party_5h,
            &self.third_party_weekly,
        ]
        .into_iter()
        .flatten()
        .filter_map(|w| w.reset_at)
        .any(|dt| dt <= now)
    }
}

/// 解析 `agy -p "/usage" --output-format json` 输出中的额度百分比与重置时间戳。
pub fn parse_antigravity_usage_json(raw: &str) -> Option<AntigravityQuotaSnapshot> {
    let start = raw.find('{')?;
    let root: Value = serde_json::from_str(&raw[start..]).ok()?;
    let groups = root.pointer("/command/data/groups")?.as_array()?;

    let mut out = AntigravityQuotaSnapshot::default();
    let mut found_any = false;

    for group in groups {
        let Some(buckets) = group.get("buckets").and_then(Value::as_array) else {
            continue;
        };
        for bucket in buckets {
            let Some(id) = bucket.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(rem) = bucket.get("remaining_fraction").and_then(Value::as_f64) else {
                continue;
            };
            let used_pct = ((1.0 - rem.clamp(0.0, 1.0)) * 100.0).round() as u8;
            let reset_at = bucket
                .get("reset_time")
                .and_then(Value::as_str)
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc))
                .filter(|dt| dt.timestamp() > 86_400);

            let info = QuotaWindowInfo { used_pct, reset_at };
            match id {
                "gemini-5h" => {
                    out.gemini_5h = Some(info);
                    found_any = true;
                }
                "gemini-weekly" => {
                    out.gemini_weekly = Some(info);
                    found_any = true;
                }
                "3p-5h" => {
                    out.third_party_5h = Some(info);
                    found_any = true;
                }
                "3p-weekly" => {
                    out.third_party_weekly = Some(info);
                    found_any = true;
                }
                _ => {}
            }
        }
    }

    found_any.then_some(out)
}

/// 将重置时间戳格式化为紧凑剩余时间（如 `<1m`、`42m`、`4h53m`、`4d17h`），已过期返回 `None`。
pub fn format_reset_countdown(reset_at: DateTime<Utc>, now: DateTime<Utc>) -> Option<String> {
    let secs = (reset_at - now).num_seconds();
    if secs <= 0 {
        return None;
    }
    let total_mins = secs / 60;
    if total_mins < 1 {
        return Some("<1m".to_string());
    }
    let days = total_mins / 1440;
    let hours = (total_mins % 1440) / 60;
    let mins = total_mins % 60;

    if days > 0 {
        if hours > 0 {
            Some(format!("{days}d{hours}h"))
        } else {
            Some(format!("{days}d"))
        }
    } else if hours > 0 {
        if mins > 0 {
            Some(format!("{hours}h{mins}m"))
        } else {
            Some(format!("{hours}h"))
        }
    } else {
        Some(format!("{mins}m"))
    }
}

#[derive(Debug, Default)]
struct QuotaCacheState {
    snapshot: Option<AntigravityQuotaSnapshot>,
    last_fetched: Option<Instant>,
    in_flight: bool,
}

fn fetch_antigravity_quota() -> Option<AntigravityQuotaSnapshot> {
    let output = std::process::Command::new("agy")
        .args(["-p", "/usage", "--output-format", "json"])
        .env("PATH", crate::pty::resolve_login_path())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_antigravity_usage_json(&stdout)
}

const MAX_TRANSCRIPT_CACHE_ENTRIES: usize = 32;

#[derive(Debug, Clone)]
struct CachedAntigravityTranscript {
    modified: SystemTime,
    len: u64,
    snapshot: Option<UsageTelemetrySnapshot>,
    project_matches: HashMap<PathBuf, bool>,
}

/// 只读解析 Antigravity CLI 本地会话日志（`~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`，带 mtime/size 缓存）。
pub struct AntigravityLocalLogProvider {
    base_dir: PathBuf,
    quota_cache: Arc<Mutex<QuotaCacheState>>,
    transcript_cache: Mutex<HashMap<PathBuf, CachedAntigravityTranscript>>,
    quota_probe_enabled: bool,
}

impl AntigravityLocalLogProvider {
    pub fn default_readonly() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        Self {
            base_dir: home.join(".gemini").join("antigravity-cli").join("brain"),
            quota_cache: Arc::new(Mutex::new(QuotaCacheState::default())),
            transcript_cache: Mutex::new(HashMap::new()),
            quota_probe_enabled: true,
        }
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            quota_cache: Arc::new(Mutex::new(QuotaCacheState::default())),
            transcript_cache: Mutex::new(HashMap::new()),
            quota_probe_enabled: false,
        }
    }

    fn read_transcript_usage(&self, project_path: &Path) -> Option<UsageTelemetrySnapshot> {
        if !self.base_dir.is_dir() {
            return None;
        }

        let mut candidates: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(&self.base_dir).ok()?.flatten() {
            let logs_dir = entry.path().join(".system_generated").join("logs");
            let transcript = logs_dir.join("transcript.jsonl");
            let path = if transcript.is_file() {
                transcript
            } else {
                let full = logs_dir.join("transcript_full.jsonl");
                if full.is_file() {
                    full
                } else {
                    continue;
                }
            };
            if let Ok(meta) = std::fs::metadata(&path)
                && let Ok(modified) = meta.modified()
            {
                candidates.push((modified, meta.len(), path));
            }
        }

        // 按最近修改时间降序，仅检查最新的若干活跃会话，避免扫描过多历史文件
        candidates.sort_by_key(|a| std::cmp::Reverse(a.0));

        let proj_full = project_path.to_string_lossy();
        let proj_name = project_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");

        let mut fallback: Option<UsageTelemetrySnapshot> = None;
        for (modified, len, path) in candidates.into_iter().take(12) {
            // 先查 (path, modified, len) 缓存，命中时零读盘零 JSON 解析
            let cached_hit = self.transcript_cache.lock().ok().and_then(|cache| {
                let entry = cache.get(&path)?;
                if entry.modified == modified && entry.len == len {
                    Some((
                        entry.snapshot.clone(),
                        entry.project_matches.get(project_path).copied(),
                    ))
                } else {
                    None
                }
            });

            let (snap_opt, matches_project) = match cached_hit {
                Some((snap_opt, Some(matched))) => (snap_opt, matched),
                Some((snap_opt, None)) => {
                    // 文件未变但首次查询该 project_path：仅匹配路径关键词，跳过 JSON 解析
                    let matched = std::fs::read_to_string(&path)
                        .map(|text| {
                            (!proj_full.is_empty() && text.contains(proj_full.as_ref()))
                                || (!proj_name.is_empty() && text.contains(proj_name))
                        })
                        .unwrap_or(false);
                    if let Ok(mut cache) = self.transcript_cache.lock()
                        && let Some(entry) = cache.get_mut(&path)
                        && entry.modified == modified
                        && entry.len == len
                    {
                        entry
                            .project_matches
                            .insert(project_path.to_path_buf(), matched);
                    }
                    (snap_opt, matched)
                }
                None => {
                    let Ok(text) = std::fs::read_to_string(&path) else {
                        continue;
                    };
                    let snap_opt = parse_usage_from_antigravity_jsonl(&text);
                    let matched = (!proj_full.is_empty() && text.contains(proj_full.as_ref()))
                        || (!proj_name.is_empty() && text.contains(proj_name));
                    let mut project_matches = HashMap::new();
                    project_matches.insert(project_path.to_path_buf(), matched);
                    if let Ok(mut cache) = self.transcript_cache.lock() {
                        if cache.len() >= MAX_TRANSCRIPT_CACHE_ENTRIES {
                            cache.clear();
                        }
                        cache.insert(
                            path,
                            CachedAntigravityTranscript {
                                modified,
                                len,
                                snapshot: snap_opt.clone(),
                                project_matches,
                            },
                        );
                    }
                    (snap_opt, matched)
                }
            };

            let Some(snap) = snap_opt else {
                continue;
            };
            if matches_project {
                return Some(snap);
            }
            // 若无显式路径命中，保留最近 2 小时内活跃的最新会话作为兜底
            if fallback.is_none()
                && modified
                    .elapsed()
                    .is_ok_and(|d| d <= Duration::from_secs(7200))
            {
                fallback = Some(snap);
            }
        }

        fallback
    }

    fn maybe_spawn_quota_refresh(&self, now: DateTime<Utc>) {
        if !self.quota_probe_enabled {
            return;
        }
        let Ok(mut guard) = self.quota_cache.lock() else {
            return;
        };
        if guard.in_flight {
            return;
        }
        let should_refresh = match guard.last_fetched {
            None => true,
            Some(last) => {
                let elapsed = last.elapsed();
                elapsed >= Duration::from_secs(180)
                    || (elapsed >= Duration::from_secs(30)
                        && guard.snapshot.as_ref().is_some_and(|s| s.has_expired(now)))
            }
        };
        if !should_refresh {
            return;
        }
        guard.in_flight = true;
        drop(guard);

        let cache = Arc::clone(&self.quota_cache);
        let _ = std::thread::Builder::new()
            .name("agy-quota".to_string())
            .spawn(move || {
                let fetched = fetch_antigravity_quota();
                if let Ok(mut guard) = cache.lock() {
                    if let Some(q) = fetched {
                        guard.snapshot = Some(q);
                    }
                    guard.last_fetched = Some(Instant::now());
                    guard.in_flight = false;
                }
            });
    }
}

impl TelemetryProvider for AntigravityLocalLogProvider {
    fn supports(&self, agent: AgentKind) -> bool {
        agent == AgentKind::Antigravity
    }

    fn read_usage(&self, project_path: &Path) -> Option<UsageTelemetrySnapshot> {
        let now = Utc::now();
        self.maybe_spawn_quota_refresh(now);

        let mut snap = self.read_transcript_usage(project_path).unwrap_or_default();
        if let Ok(guard) = self.quota_cache.lock()
            && let Some(ref quota) = guard.snapshot
        {
            quota.apply_to(&mut snap, now);
        }

        if snap != UsageTelemetrySnapshot::default() {
            Some(snap)
        } else {
            None
        }
    }
}

/// 从 Antigravity CLI `transcript.jsonl` 中累计 `input_tokens` / `cache_read_tokens` / `output_tokens` 并估算费用。
pub fn parse_usage_from_antigravity_jsonl(content: &str) -> Option<UsageTelemetrySnapshot> {
    let mut total_uncached_input = 0u64;
    let mut total_cache_read = 0u64;
    let mut total_output = 0u64;
    let mut last_model: Option<String> = None;
    let mut last_effort: Option<String> = None;
    let mut found_any = false;

    for line in content.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(m) = v.get("model").and_then(Value::as_str) {
            let (base, eff) = split_model_and_effort(m);
            last_model = Some(base);
            if eff.is_some() {
                last_effort = eff;
            }
        }
        let inp = v.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cache = v
            .get("cache_read_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let out = v.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
        if inp > 0 || cache > 0 || out > 0 {
            total_uncached_input += inp;
            total_cache_read += cache;
            total_output += out;
            found_any = true;
        }
    }

    if !found_any {
        return None;
    }

    let total_tokens = total_uncached_input + total_cache_read + total_output;
    let is_claude = last_model
        .as_deref()
        .is_some_and(|m| m.contains("claude") || m.contains("sonnet") || m.contains("opus"));
    let (in_rate, cache_rate, out_rate) = if is_claude {
        (3.0, 0.3, 15.0)
    } else {
        (1.25, 0.125, 10.0)
    };
    let est_cost = (total_uncached_input as f64 * in_rate
        + total_cache_read as f64 * cache_rate
        + total_output as f64 * out_rate)
        / 1_000_000.0;

    Some(UsageTelemetrySnapshot {
        model: last_model,
        effort: last_effort,
        total_tokens: Some(total_tokens),
        estimated_cost_usd: Some(est_cost),
        tokens_per_sec: None,
        window_5h_pct: None,
        window_5h_reset: None,
        window_7d_pct: None,
        window_7d_reset: None,
    })
}

fn split_model_and_effort(raw: &str) -> (String, Option<String>) {
    let trimmed = raw.trim();
    for suffix in ["-xhigh", "-high", "-medium", "-low", "-minimal"] {
        if let Some(base) = trimmed.strip_suffix(suffix) {
            let eff = suffix.trim_start_matches('-').to_ascii_uppercase();
            return (base.to_string(), Some(eff));
        }
    }
    (trimmed.to_string(), None)
}

/// 聚合所有已注册的只读 TelemetryProvider。
pub struct TelemetryRegistry {
    providers: Vec<Box<dyn TelemetryProvider>>,
}

impl TelemetryRegistry {
    pub fn with_defaults() -> Self {
        Self {
            providers: vec![
                Box::new(AntigravityLocalLogProvider::default_readonly()),
                Box::new(ClaudeLocalLogProvider::default_readonly()),
            ],
        }
    }

    pub fn query(&self, agent: AgentKind, project_path: &Path) -> UsageTelemetrySnapshot {
        for p in &self.providers {
            if p.supports(agent)
                && let Some(snap) = p.read_usage(project_path)
            {
                return snap;
            }
        }
        UsageTelemetrySnapshot::default()
    }
}

impl Default for TelemetryRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_jsonl_usage_and_degrades_gracefully_when_empty() {
        assert_eq!(parse_usage_from_jsonl(""), None);
        assert_eq!(UsageTelemetrySnapshot::default().format_tokens(), "--");
        assert_eq!(
            UsageTelemetrySnapshot::default().format_quota(),
            "5h -- · 7d --"
        );

        let sample = r#"
{"message":{"model":"claude-opus-4","usage":{"input_tokens":1200,"output_tokens":300}}}
{"message":{"model":"claude-opus-4","usage":{"input_tokens":800,"output_tokens":200}}}
"#;
        let parsed = parse_usage_from_jsonl(sample).expect("parsed usage");
        assert_eq!(parsed.model.as_deref(), Some("claude-opus-4"));
        assert_eq!(parsed.total_tokens, Some(2500));
        assert_eq!(parsed.format_tokens(), "2k");
    }

    #[test]
    fn parses_antigravity_cli_terminal_model_effort_and_limits() {
        let screen = r#"
Antigravity CLI 1.5.20
Gemini 4 Neon (Medium)
~/projects/one-rust
[one-rust](main ?37)
Limit: 3p-5h:░░░░ 0% | 3p-weekly:░░ 2% | gemini-5h:░░░░ 4% | gemini-weekly:▓▓▓ 67% | 1.0M Ctx:0%
Model: Gemini 4 Neon/medium/auto
"#;
        let snap = parse_usage_from_terminal_text(screen, Some(94.4));
        assert_eq!(snap.model.as_deref(), Some("gemini-4-neon"));
        assert_eq!(snap.effort.as_deref(), Some("MEDIUM"));
        assert_eq!(snap.window_5h_pct, Some(4));
        assert_eq!(snap.window_7d_pct, Some(67));
        assert_eq!(snap.format_speed(), "94.4 t/s");
        assert_eq!(snap.total_tokens, None);

        let screen_with_ctx = "Limit: gemini-5h: 13% | gemini-weekly: 3% | 1.0M Ctx:12% | Cost: $0.53";
        let snap2 = parse_usage_from_terminal_text(screen_with_ctx, None);
        assert_eq!(snap2.total_tokens, Some(120_000));
        assert_eq!(snap2.format_tokens(), "120k");
        assert_eq!(snap2.format_cost(), "$0.53");

        let screen_with_reset =
            "Limit: gemini-5h:░░░░ 4% 4h53m | gemini-weekly:▓▓▓ 67% 4d17h | 1.0M Ctx:12%";
        let snap3 = parse_usage_from_terminal_text(screen_with_reset, None);
        assert_eq!(snap3.window_5h_pct, Some(4));
        assert_eq!(snap3.window_5h_reset.as_deref(), Some("4h53m"));
        assert_eq!(snap3.window_7d_pct, Some(67));
        assert_eq!(snap3.window_7d_reset.as_deref(), Some("4d17h"));
    }

    #[test]
    fn parses_antigravity_usage_json_and_formats_countdown() {
        let now = DateTime::parse_from_rfc3339("2026-12-01T08:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        // 各档位倒计时格式化
        assert_eq!(
            format_reset_countdown(
                DateTime::parse_from_rfc3339("2026-12-01T07:59:59Z")
                    .unwrap()
                    .with_timezone(&Utc),
                now
            ),
            None
        );
        assert_eq!(
            format_reset_countdown(
                DateTime::parse_from_rfc3339("2026-12-01T08:00:30Z")
                    .unwrap()
                    .with_timezone(&Utc),
                now
            ).as_deref(),
            Some("<1m")
        );
        assert_eq!(
            format_reset_countdown(
                DateTime::parse_from_rfc3339("2026-12-01T08:42:00Z")
                    .unwrap()
                    .with_timezone(&Utc),
                now
            ).as_deref(),
            Some("42m")
        );
        assert_eq!(
            format_reset_countdown(
                DateTime::parse_from_rfc3339("2026-12-01T12:53:00Z")
                    .unwrap()
                    .with_timezone(&Utc),
                now
            ).as_deref(),
            Some("4h53m")
        );
        assert_eq!(
            format_reset_countdown(
                DateTime::parse_from_rfc3339("2026-12-06T01:00:00Z")
                    .unwrap()
                    .with_timezone(&Utc),
                now
            ).as_deref(),
            Some("4d17h")
        );

        let raw = r#"
INFO some leading log line
{"conversation_id":"","status":"SUCCESS","command":{"name":"usage","data":{"groups":[
  {"name":"Gemini Models","buckets":[
    {"id":"gemini-weekly","remaining_fraction":0.79,"reset_time":"2026-12-06T01:00:00Z"},
    {"id":"gemini-5h","remaining_fraction":0.996,"reset_time":"2026-12-01T12:53:00Z"}
  ]},
  {"name":"Claude and GPT models","buckets":[
    {"id":"3p-weekly","remaining_fraction":0.95,"reset_time":"2026-12-03T04:00:00Z"},
    {"id":"3p-5h","remaining_fraction":1.0,"reset_time":"1970-01-01T00:00:00Z"}
  ]}
]}}}
"#;
        let quota = parse_antigravity_usage_json(raw).expect("parsed antigravity usage json");
        assert_eq!(quota.gemini_5h.as_ref().unwrap().used_pct, 0);
        assert_eq!(quota.gemini_weekly.as_ref().unwrap().used_pct, 21);
        assert!(quota.third_party_5h.as_ref().unwrap().reset_at.is_none());

        // Gemini 模型优先选择 gemini-* 组
        let mut gemini_snap = UsageTelemetrySnapshot {
            model: Some("gemini-4-neon".to_string()),
            ..UsageTelemetrySnapshot::default()
        };
        quota.apply_to(&mut gemini_snap, now);
        assert_eq!(gemini_snap.window_5h_pct, Some(0));
        assert_eq!(gemini_snap.window_5h_reset.as_deref(), Some("4h53m"));
        assert_eq!(gemini_snap.window_7d_pct, Some(21));
        assert_eq!(gemini_snap.window_7d_reset.as_deref(), Some("4d17h"));

        // Claude/GPT 模型优先选择 3p-* 组（且 1970-01-01 占位时间不显示倒计时）
        let mut claude_snap = UsageTelemetrySnapshot {
            model: Some("claude-opus-5.5".to_string()),
            ..UsageTelemetrySnapshot::default()
        };
        quota.apply_to(&mut claude_snap, now);
        assert_eq!(claude_snap.window_5h_pct, Some(0));
        assert_eq!(claude_snap.window_5h_reset, None);
        assert_eq!(claude_snap.window_7d_pct, Some(5));
        assert_eq!(claude_snap.window_7d_reset.as_deref(), Some("1d20h"));
    }

    #[test]
    fn parses_antigravity_transcript_jsonl_tokens_and_cost() {
        let sample = r#"
{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"hello"}
{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-4-neon-medium","input_tokens":20000,"cache_read_tokens":0,"output_tokens":1000}
{"step_index":4,"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-4-neon-medium","input_tokens":4000,"cache_read_tokens":16000,"output_tokens":500}
"#;
        let parsed = parse_usage_from_antigravity_jsonl(sample).expect("parsed antigravity usage");
        assert_eq!(parsed.model.as_deref(), Some("gemini-4-neon"));
        assert_eq!(parsed.effort.as_deref(), Some("MEDIUM"));
        assert_eq!(parsed.total_tokens, Some(41_500));
        assert_eq!(parsed.format_tokens(), "42k");
        let cost = parsed.estimated_cost_usd.expect("cost");
        assert!(cost > 0.04 && cost < 0.06);
    }

    #[test]
    fn caches_jsonl_logs_by_mtime_and_size_and_invalidates_on_update() {
        let root = std::env::temp_dir().join(format!("agentone-cache-test-{}", uuid::Uuid::new_v4()));
        let agy_logs = root.join("agy").join("sess-1").join(".system_generated").join("logs");
        let claude_proj = root.join("claude").join("-tmp-demo-proj");
        std::fs::create_dir_all(&agy_logs).unwrap();
        std::fs::create_dir_all(&claude_proj).unwrap();

        let proj_path = PathBuf::from("/tmp/demo-proj");

        // 构造约 1.2 MB 的真实体量 JSONL（6000 行）用于验证缓存正确性与冷/热性能对比
        let mut agy_body = String::with_capacity(1_200_000);
        agy_body.push_str(
            "{\"step_index\":0,\"source\":\"USER_EXPLICIT\",\"content\":\"/tmp/demo-proj\"}\n",
        );
        for i in 1..=6000 {
            agy_body.push_str(&format!(
                "{{\"step_index\":{i},\"model\":\"gemini-4-neon-medium\",\"input_tokens\":100,\"cache_read_tokens\":50,\"output_tokens\":25,\"payload\":\"padding_for_realistic_jsonl_line_length_0123456789abcdef\"}}\n"
            ));
        }
        let agy_file = agy_logs.join("transcript.jsonl");
        std::fs::write(&agy_file, &agy_body).unwrap();

        let mut claude_body = String::with_capacity(1_200_000);
        for _ in 0..6000 {
            claude_body.push_str(
                "{\"message\":{\"model\":\"claude-opus-4\",\"usage\":{\"input_tokens\":100,\"output_tokens\":25},\"padding\":\"0123456789abcdef0123456789abcdef\"}}\n",
            );
        }
        let claude_file = claude_proj.join("session.jsonl");
        std::fs::write(&claude_file, &claude_body).unwrap();

        let agy_prov = AntigravityLocalLogProvider::with_base_dir(root.join("agy"));
        let claude_prov = ClaudeLocalLogProvider::with_base_dir(root.join("claude"));

        // 1. 冷读取（首次全量读盘 + JSON 解析）
        let t0 = Instant::now();
        let agy_cold = agy_prov.read_usage(&proj_path).expect("agy cold");
        let agy_cold_us = t0.elapsed().as_micros();

        let t1 = Instant::now();
        let claude_cold = claude_prov.read_usage(&proj_path).expect("claude cold");
        let claude_cold_us = t1.elapsed().as_micros();

        assert_eq!(agy_cold.total_tokens, Some(6000 * 175));
        assert_eq!(claude_cold.total_tokens, Some(6000 * 125));

        // 2. 热读取（20 次平均，验证命中 mtime+size 缓存，零读盘零 JSON 解析）
        let t2 = Instant::now();
        for _ in 0..20 {
            let hit = agy_prov.read_usage(&proj_path).expect("agy warm");
            assert_eq!(hit.total_tokens, agy_cold.total_tokens);
        }
        let agy_warm_us = t2.elapsed().as_micros() / 20;

        let t3 = Instant::now();
        for _ in 0..20 {
            let hit = claude_prov.read_usage(&proj_path).expect("claude warm");
            assert_eq!(hit.total_tokens, claude_cold.total_tokens);
        }
        let claude_warm_us = t3.elapsed().as_micros() / 20;

        eprintln!(
            "[BENCH] Antigravity JSONL (6000 lines, ~1.0MB): cold={}us, warm={}us",
            agy_cold_us, agy_warm_us
        );
        eprintln!(
            "[BENCH] Claude JSONL      (6000 lines, ~0.8MB): cold={}us, warm={}us",
            claude_cold_us, claude_warm_us
        );

        // 3. 文件追加后自动失效并重新解析
        agy_body.push_str(
            "{\"step_index\":6001,\"model\":\"gemini-4-neon-medium\",\"input_tokens\":1000,\"cache_read_tokens\":0,\"output_tokens\":500}\n",
        );
        std::fs::write(&agy_file, &agy_body).unwrap();
        let agy_updated = agy_prov.read_usage(&proj_path).expect("agy updated");
        assert_eq!(agy_updated.total_tokens, Some(6000 * 175 + 1500));

        claude_body.push_str(
            "{\"message\":{\"model\":\"claude-opus-4\",\"usage\":{\"input_tokens\":1000,\"output_tokens\":500}}}\n",
        );
        std::fs::write(&claude_file, &claude_body).unwrap();
        let claude_updated = claude_prov.read_usage(&proj_path).expect("claude updated");
        assert_eq!(claude_updated.total_tokens, Some(6000 * 125 + 1500));

        let _ = std::fs::remove_dir_all(&root);
    }
}
