use anyhow::{Context, Result};
use flume::{Receiver, Sender};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

static LOGIN_PATH: OnceLock<String> = OnceLock::new();

/// 获取 macOS 用户登录 Shell 的完整 PATH（避免 .app 打包后找不到 agy/claude/node/cargo）。
pub fn resolve_login_path() -> &'static str {
    LOGIN_PATH.get_or_init(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        let probed = std::process::Command::new(&shell)
            .args(["-l", "-c", "printf %s \"$PATH\""])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());

        let mut parts: Vec<String> = probed
            .unwrap_or_else(|| std::env::var("PATH").unwrap_or_default())
            .split(':')
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();

        let home = std::env::var("HOME").unwrap_or_default();
        let fallbacks = [
            "/opt/homebrew/bin".to_string(),
            "/opt/homebrew/sbin".to_string(),
            "/usr/local/bin".to_string(),
            format!("{home}/.cargo/bin"),
            format!("{home}/.local/bin"),
            "/usr/bin".to_string(),
            "/bin".to_string(),
            "/usr/sbin".to_string(),
            "/sbin".to_string(),
        ];

        for fb in fallbacks {
            if !fb.is_empty() && !parts.iter().any(|p| p == &fb) {
                parts.push(fb);
            }
        }
        parts.join(":")
    })
}

/// 启动单个 PTY 会话的配置。
#[derive(Debug, Clone)]
pub struct PtyConfig {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub cols: u16,
    pub rows: u16,
    pub extra_env: Vec<(String, String)>,
}

impl PtyConfig {
    pub fn default_shell(cwd: PathBuf, cols: u16, rows: u16) -> Self {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        Self {
            program: shell,
            args: vec!["-l".to_string()],
            cwd,
            cols: cols.max(20),
            rows: rows.max(5),
            extra_env: Vec::new(),
        }
    }
}

/// 单个 PTY 会话句柄（支持并发写入、Resize 与 PGID 进程组回收）。
pub struct PtyHandle {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
    pid: Option<u32>,
    alive: Arc<AtomicBool>,
    last_output_ms: Arc<AtomicI64>,
    closed: AtomicBool,
}

impl PtyHandle {
    /// 启动新的 PTY 子进程并返回句柄与输出接收通道。
    pub fn spawn(config: PtyConfig) -> Result<(Self, Receiver<Vec<u8>>)> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: config.rows.max(5),
                cols: config.cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("failed to open native pty")?;

        let mut cmd = CommandBuilder::new(&config.program);
        for arg in &config.args {
            cmd.arg(arg);
        }
        if config.cwd.exists() {
            cmd.cwd(&config.cwd);
        }

        // 注入完整终端环境变量与用户登录 PATH
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("LANG", "en_US.UTF-8");
        cmd.env("LC_ALL", "en_US.UTF-8");
        cmd.env("PATH", resolve_login_path());
        for (k, v) in &config.extra_env {
            cmd.env(k, v);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("failed to spawn pty command: {}", config.program))?;
        let pid = child.process_id();

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("failed to clone pty reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("failed to take pty writer")?;

        let (tx, rx): (Sender<Vec<u8>>, Receiver<Vec<u8>>) = flume::bounded(512);
        let alive = Arc::new(AtomicBool::new(true));
        let alive_reader = Arc::clone(&alive);
        let last_output_ms = Arc::new(AtomicI64::new(chrono::Utc::now().timestamp_millis()));
        let last_output_reader = Arc::clone(&last_output_ms);

        std::thread::Builder::new()
            .name(format!("pty-reader-{}", pid.unwrap_or(0)))
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let chunk = &buf[..n];
                            if has_meaningful_pty_output(chunk) {
                                last_output_reader.store(
                                    chrono::Utc::now().timestamp_millis(),
                                    Ordering::Relaxed,
                                );
                            }
                            if tx.send(chunk.to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                alive_reader.store(false, Ordering::Relaxed);
            })
            .context("failed to spawn pty reader thread")?;

        Ok((
            Self {
                master: Mutex::new(pair.master),
                writer: Mutex::new(writer),
                child: Mutex::new(child),
                pid,
                alive,
                last_output_ms,
                closed: AtomicBool::new(false),
            },
            rx,
        ))
    }

    pub fn write_bytes(&self, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let mut w = self
            .writer
            .lock()
            .map_err(|_| anyhow::anyhow!("pty writer lock poisoned"))?;
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let master = self
            .master
            .lock()
            .map_err(|_| anyhow::anyhow!("pty master lock poisoned"))?;
        master.resize(PtySize {
            rows: rows.max(2),
            cols: cols.max(10),
            pixel_width: 0,
            pixel_height: 0,
        })?;
        Ok(())
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn last_output_ms(&self) -> i64 {
        self.last_output_ms.load(Ordering::Relaxed)
    }

    /// 安全回收整个 PGID 进程组（SIGHUP -> SIGTERM -> 超时 SIGKILL），杜绝孤儿进程。
    pub fn shutdown(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.alive.store(false, Ordering::Relaxed);

        if let Some(pid) = self.pid {
            let pgid = pid as libc::pid_t;
            unsafe {
                libc::killpg(pgid, libc::SIGHUP);
                libc::killpg(pgid, libc::SIGTERM);
            }

            // 等待最多 250ms 优雅退出
            for _ in 0..10 {
                if let Ok(mut child) = self.child.lock()
                    && matches!(child.try_wait(), Ok(Some(_)))
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }

            // 强制清理残留进程组
            unsafe {
                libc::killpg(pgid, libc::SIGKILL);
            }
        }

        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.try_wait();
        }
    }
}

impl Drop for PtyHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 判断单个 PTY 输出块是否包含实质可见内容（过滤光标闪烁、ANSI 控制序列、空重绘及单字符按键回显）。
pub fn has_meaningful_pty_output(bytes: &[u8]) -> bool {
    let mut i = 0usize;
    let mut visible_bytes = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == 0x1b {
            // 跳过 ANSI ESC / CSI / OSC 转义序列
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'[' => {
                    i += 1;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                }
                b']' => {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                _ => {
                    i += 1;
                }
            }
            continue;
        }

        // 识别 UTF-8 Braille 旋转加载符（U+2800..=U+28FF: E2 A0..A3 80..BF）
        if b == 0xe2
            && i + 2 < bytes.len()
            && (0xa0..=0xa3).contains(&bytes[i + 1])
            && (0x80..=0xbf).contains(&bytes[i + 2])
        {
            return true;
        }

        if b >= 0x21 && b != 0x7f {
            visible_bytes += 1;
            if visible_bytes >= 4 {
                return true;
            }
        }
        i += 1;
    }

    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn filters_ansi_only_and_single_char_echo_from_meaningful_output() {
        // 光标闪烁与空控制序列不应触发 Running
        assert!(!super::has_meaningful_pty_output(b"\x1b[?25l\x1b[?25h"));
        assert!(!super::has_meaningful_pty_output(b"\x1b]0;title\x07\x1b[2K\r"));
        // 单字符按键回显不应触发 Running
        assert!(!super::has_meaningful_pty_output(b"j"));
        assert!(!super::has_meaningful_pty_output(b"ab"));
        // Braille 旋转加载符与正常流式文本应触发 Running
        assert!(super::has_meaningful_pty_output("⠋".as_bytes()));
        assert!(super::has_meaningful_pty_output(b"\x1b[32mThinking...\x1b[0m"));
    }

    use super::*;

    #[test]
    fn login_path_includes_standard_bins() {
        let path = resolve_login_path();
        assert!(path.contains("/usr/bin"));
        assert!(path.contains("/opt/homebrew/bin"));
    }

    #[test]
    fn pty_spawn_echo_and_killpg_cleans_child_tree() {
        let cfg = PtyConfig {
            program: "/bin/sh".to_string(),
            args: vec![
                "-c".to_string(),
                "echo HELLO_ONERUST_PTY; sleep 30".to_string(),
            ],
            cwd: std::env::temp_dir(),
            cols: 80,
            rows: 24,
            extra_env: Vec::new(),
        };
        let (handle, rx) = PtyHandle::spawn(cfg).expect("spawn pty");
        let pid = handle.pid().expect("child pid") as libc::pid_t;

        let mut collected = String::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(100)) {
                collected.push_str(&String::from_utf8_lossy(&chunk));
                if collected.contains("HELLO_ONERUST_PTY") {
                    break;
                }
            }
        }
        assert!(
            collected.contains("HELLO_ONERUST_PTY"),
            "unexpected pty output: {collected:?}"
        );

        // Drop 触发 PGID 进程组回收
        drop(handle);
        std::thread::sleep(Duration::from_millis(100));

        // 确认子进程已彻底退出
        let still_alive = unsafe { libc::kill(pid, 0) == 0 };
        assert!(!still_alive, "child process {pid} survived shutdown!");
    }
}
