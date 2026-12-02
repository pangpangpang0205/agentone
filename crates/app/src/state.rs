use crate::ui::dashboard::SystemLoadCardView;
use crate::ui::sidebar::BrandGlareView;
use crate::ui::titlebar::TitlebarGlowView;
use crate::ui::weather_fx::WeatherFxView;
use chrono::{DateTime, Utc};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use workbench_core::agent::AgentRegistry;
use workbench_core::agent::status::{
    MIN_TASK_RUN_DURATION_MS, NOTIFICATION_COOLDOWN_MS, NotificationReason,
    SESSION_STARTUP_GRACE_MS, SessionActivityProbe, collect_parents_with_children,
    default_ephemeral_session_title, default_session_title, detect_needs_attention,
    evaluate_session_status_with_hysteresis, infer_session_title_from_terminal,
    is_auto_replaceable_title, new_process_scanner, play_soft_notification_sound,
};
use workbench_core::gemini_bridge::{
    GEMINI_BUNDLE_ID, HandoffContext, HandoffOptions, build_handoff_markdown,
    is_gemini_app_installed, launch_or_focus_gemini_app,
};
use workbench_core::git::GitWatcher;
use workbench_core::git::worktree::{create_session_worktree, remove_session_worktree};
use workbench_core::model::{
    AgentKind, GitRepoStatus, Project, Session, SessionStatus, SystemTelemetrySample,
    TelemetryRingBuffer,
};
use workbench_core::scratch::{
    cleanup_stale_scratch_dirs, create_scratch_dir, remove_scratch_dir,
    remove_scratch_dir_if_empty,
};
use workbench_core::storage::WorkbenchStore;
use workbench_core::telemetry::SystemMonitor;
use workbench_core::telemetry::provider::{
    TelemetryRegistry, UsageTelemetrySnapshot, parse_usage_from_terminal_text,
};
use workbench_terminal::TerminalView;

/// 右侧主视口路由模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewportMode {
    Terminal,
    Matrix,
    FilesDiff,
    Dashboard,
}

/// Files & Diff 展示模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffDisplayMode {
    Unified,
    Split,
}

/// 新建会话选择器目标（归属指定项目，或独立沙盒临时会话）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentPickerTarget {
    Project(String),
    Ephemeral,
}

/// 记录单个会话的任务连续运行、迟滞防抖与通知冷却状态，过滤普通 Ready/Running 抖动。
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionTaskTracker {
    pub spawned_at_ms: i64,
    pub running_since_ms: Option<i64>,
    pub last_notified_ms: i64,
    pub consecutive_busy_child_hits: u8,
    pub last_running_signal_ms: i64,
}

/// 桌面工作台统一根状态（由 GPUI Entity 托管）。
pub struct WorkbenchView {
    pub store: WorkbenchStore,
    pub agents: AgentRegistry,
    pub _telemetry_providers: Arc<TelemetryRegistry>,
    pub git_watcher: GitWatcher,
    pub _sys_monitor: SystemMonitor,
    pub projects: Vec<Project>,
    pub sessions: Vec<Session>,
    pub terminals: HashMap<String, Entity<TerminalView>>,
    pub git_statuses: HashMap<String, GitRepoStatus>,
    pub telemetry: TelemetryRingBuffer,
    pub active_usage: UsageTelemetrySnapshot,
    pub active_project_id: Option<String>,
    pub active_session_id: Option<String>,
    pub mode: ViewportMode,
    pub diff_mode: DiffDisplayMode,
    pub matrix_cols: usize,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub selected_diff_file_idx: usize,
    pub pending_focus_terminal: bool,
    pub agent_picker_target: Option<AgentPickerTarget>,
    pub ephemeral_collapsed: bool,
    pub promote_session_id: Option<String>,
    pub new_session_use_worktree: bool,
    pub new_session_name_input: Option<Entity<InputState>>,
    pub pending_clear_new_session_name: bool,
    pub rename_session_id: Option<String>,
    pub rename_input: Option<Entity<InputState>>,
    pub pending_rename_prefill: Option<String>,
    pub confirm_close_session_id: Option<String>,
    /// 关闭会话确认弹窗当前选中的按钮索引（0: 取消, 1: 关闭会话）。
    pub close_confirm_selected_action: usize,
    pub modal_focus_handle: FocusHandle,
    pub pending_focus_modal: bool,
    /// 任务执行完成或需要人工介入且尚未查看的会话 ID 集合（在左侧会话行显示小红点）。
    pub unread_sessions: HashSet<String>,
    pub session_task_trackers: HashMap<String, SessionTaskTracker>,
    /// 是否打开科技感 About Agentone 弹层。
    pub show_about_modal: bool,
    /// 是否打开原生 Gemini App 联动协同面板。
    pub show_gemini_bridge_modal: bool,
    /// Gemini App 联动弹窗当前选中的操作按钮索引（0: 复制并切换, 1: 仅唤起, 2: 左右贴边分屏）。
    pub gemini_bridge_selected_action: usize,
    /// 本机是否已检测到原生 Gemini.app。
    pub gemini_app_installed: bool,
    /// 交接给 Gemini App 的上下文打包开关。
    pub gemini_handoff_opts: HandoffOptions,
    /// 左下角轻量提示条文本与过期时间戳。
    pub toast_message: Option<String>,
    pub toast_expires_at_ms: i64,
    /// 仅在 About 弹层打开时推进的星轨动画相位（弧度）。
    pub glare_phase: f32,
    /// 独立局部重绘的顶栏流光、侧边栏品牌炫光、全局氛围天气特效与系统负载动态卡片子实体（避免触发根视图重建）。
    pub titlebar_glow: Entity<TitlebarGlowView>,
    pub brand_glare: Entity<BrandGlareView>,
    pub weather_fx: Entity<WeatherFxView>,
    pub load_chart: Entity<SystemLoadCardView>,
    /// 缓存上次已解析的活跃终端 `(session_id, generation)`，空闲终端跳过重复 `visible_text()` 扫描。
    last_parsed_terminal_gen: Option<(String, u64)>,
    /// 缓存各会话上次「需要人工介入」检测对应的终端 `generation`，避免静止终端重复扫描。
    last_attention_gen: HashMap<String, (u64, bool)>,
    /// 侧边栏拖拽重排项目时的目标间隔槽位（0..=projects.len()）。
    pub project_drop_slot: Option<usize>,
    /// 侧边栏拖拽重排会话时的目标间隔槽位（(None=临时会话组 | Some(project_id), 0..=group_len)）。
    pub session_drop_slot: Option<(Option<String>, usize)>,
}

impl WorkbenchView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = WorkbenchStore::open_default()
            .or_else(|_| WorkbenchStore::open_in_memory())
            .expect("failed to initialize sqlite store");

        let mut projects = store.list_projects().unwrap_or_default();
        if projects.is_empty()
            && let Ok(cwd) = std::env::current_dir()
            && cwd.join(".git").exists()
            && let Ok(proj) = store.add_project(&cwd)
        {
            projects.push(proj);
        }

        let mut sessions = store.list_sessions().unwrap_or_default();
        if sessions.is_empty()
            && let Some(first_proj) = projects.first()
        {
            let now = Utc::now();
            let s = Session {
                id: uuid::Uuid::new_v4().to_string(),
                project_id: first_proj.id.clone(),
                agent: AgentKind::Terminal,
                title: "zsh 主终端".to_string(),
                model: None,
                status: SessionStatus::Ready,
                pinned: false,
                sort_order: 0,
                worktree_path: None,
                ephemeral: false,
                scratch_dir: None,
                created_at: now,
                updated_at: now,
            };
            let _ = store.upsert_session(&s);
            sessions.push(s);
        }

        let active_project_id = projects.first().map(|p| p.id.clone());
        let active_session_id = sessions.first().map(|s| s.id.clone());
        let sidebar_width = store
            .get_pref("sidebar_width")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(272.0)
            .clamp(220.0, 420.0);

        let (git_tx, git_rx) = flume::unbounded::<GitRepoStatus>();
        let git_watcher = GitWatcher::spawn(git_tx);
        for p in &projects {
            git_watcher.watch_project(p.id.clone(), p.path.clone());
        }

        let (sys_tx, sys_rx) = flume::unbounded::<SystemTelemetrySample>();
        let sys_monitor = SystemMonitor::spawn(sys_tx);

        let active_parents: Arc<Mutex<HashSet<u32>>> = Arc::new(Mutex::new(HashSet::new()));
        let active_parents_bg = Arc::clone(&active_parents);
        let _ = std::thread::Builder::new()
            .name("session-status-scanner".to_string())
            .spawn(move || {
                let Some(mut scanner) = new_process_scanner() else {
                    return;
                };
                loop {
                    let parents = collect_parents_with_children(&mut scanner);
                    if let Ok(mut guard) = active_parents_bg.lock() {
                        *guard = parents;
                    }
                    std::thread::sleep(Duration::from_millis(1500));
                }
            });

        let telemetry_providers = Arc::new(TelemetryRegistry::with_defaults());
        let providers_bg = Arc::clone(&telemetry_providers);

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut tick_count: u64 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                tick_count = tick_count.wrapping_add(1);

                let mut git_updates = Vec::new();
                while let Ok(st) = git_rx.try_recv() {
                    git_updates.push(st);
                }

                let mut sys_updates = Vec::new();
                while let Ok(sample) = sys_rx.try_recv() {
                    sys_updates.push(sample);
                }

                let check_status = tick_count.is_multiple_of(3);
                let check_usage = tick_count == 3 || tick_count.is_multiple_of(24);
                if git_updates.is_empty() && sys_updates.is_empty() && !check_status && !check_usage
                {
                    continue;
                }

                let parents_snapshot = if check_status {
                    active_parents
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default()
                } else {
                    HashSet::new()
                };

                // 每 5 秒在后台只读解析一次当前会话的 CLI usage 日志
                let usage_snapshot = if check_usage {
                    let target = this
                        .read_with(cx, |view, _| {
                            let sess = view.active_session()?;
                            let path = if sess.ephemeral {
                                sess.scratch_dir.clone()?
                            } else {
                                view.projects
                                    .iter()
                                    .find(|p| p.id == sess.project_id)?
                                    .path
                                    .clone()
                            };
                            Some((sess.agent, path))
                        })
                        .ok()
                        .flatten();
                    if let Some((agent, path)) = target {
                        let prov = Arc::clone(&providers_bg);
                        Some(
                            cx.background_executor()
                                .spawn(async move { prov.query(agent, &path) })
                                .await,
                        )
                    } else {
                        None
                    }
                } else {
                    None
                };

                let updated = this.update(cx, |view, cx| {
                    let mut changed = false;
                    if view.toast_message.is_some()
                        && Utc::now().timestamp_millis() >= view.toast_expires_at_ms
                    {
                        view.toast_message = None;
                        changed = true;
                    }
                    for st in git_updates {
                        view.git_statuses.insert(st.project_id.clone(), st);
                        changed = true;
                    }
                    for sample in sys_updates {
                        view.telemetry.push(sample);
                        changed = true;
                    }
                    if check_status && view.refresh_session_statuses(&parents_snapshot, cx) {
                        changed = true;
                    }
                    // 仅当活跃终端内容发生变化、有实时吞吐变化或新日志快照到达时才提取文本并解析，避免空闲重复加锁扫描
                    if check_status
                        && let Some(term_entity) = view.active_terminal()
                    {
                        let ts = term_entity.read(cx).terminal_state();
                        let cur_gen = ts.generation();
                        let live_tps = ts.live_tokens_per_sec();
                        let active_id_owned = view.active_session_id.clone().unwrap_or_default();
                        let gen_changed = view
                            .last_parsed_terminal_gen
                            .as_ref()
                            .is_none_or(|(sid, g)| sid != &active_id_owned || *g != cur_gen);
                        let tps_changed = live_tps != view.active_usage.tokens_per_sec;

                        if gen_changed || usage_snapshot.is_some() || tps_changed {
                            if gen_changed {
                                view.last_parsed_terminal_gen = Some((active_id_owned.clone(), cur_gen));
                            }
                            let screen_text = if gen_changed {
                                Some(ts.visible_text())
                            } else {
                                None
                            };
                            let mut parsed = if let Some(ref text) = screen_text {
                                parse_usage_from_terminal_text(text, live_tps)
                            } else {
                                let mut kept = view.active_usage.clone();
                                kept.tokens_per_sec = live_tps;
                                kept
                            };
                            if let Some(ref log_usage) = usage_snapshot {
                                // 本地日志的累计 Token 与估算费用更准确，优先采纳，其余字段由终端实时解析补全
                                if log_usage.total_tokens.is_some() {
                                    parsed.total_tokens = log_usage.total_tokens;
                                }
                                if log_usage.estimated_cost_usd.is_some() {
                                    parsed.estimated_cost_usd = log_usage.estimated_cost_usd;
                                }
                                parsed.merge_fallback(log_usage);
                            } else {
                                // 保留之前已解析到的持久 Token/费用/模型字段，避免切换瞬间闪烁
                                let mut prev_keep = view.active_usage.clone();
                                prev_keep.tokens_per_sec = None;
                                parsed.merge_fallback(&prev_keep);
                            }
                            if parsed != view.active_usage {
                                view.active_usage = parsed.clone();
                                changed = true;
                            }
                            // 将探测到的真实模型与首条提问语义标题同步到左侧会话行
                            if let Some(sess) =
                                view.sessions.iter_mut().find(|s| s.id == active_id_owned)
                            {
                                if let Some(ref model_name) = parsed.model {
                                    let display_model = match &parsed.effort {
                                        Some(eff) => {
                                            format!("{}-{}", model_name, eff.to_ascii_lowercase())
                                        }
                                        None => model_name.clone(),
                                    };
                                    if sess.model.as_deref() != Some(display_model.as_str()) {
                                        sess.model = Some(display_model);
                                        changed = true;
                                    }
                                }
                                if let Some(ref text) = screen_text
                                    && is_auto_replaceable_title(&sess.title)
                                    && let Some(inferred) =
                                        infer_session_title_from_terminal(text)
                                {
                                    sess.title = inferred;
                                    sess.updated_at = Utc::now();
                                    if !sess.ephemeral {
                                        let _ = view.store.upsert_session(sess);
                                    }
                                    changed = true;
                                }
                            }
                        }
                    } else if let Some(usage) = usage_snapshot
                        && usage != view.active_usage
                    {
                        view.active_usage = usage;
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                });

                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        let titlebar_glow = cx.new(TitlebarGlowView::new);
        let weather_fx = cx.new(WeatherFxView::new);
        let self_weak = cx.entity().downgrade();
        let brand_glare = cx.new(|cx| BrandGlareView::new(self_weak.clone(), cx));
        let load_chart = cx.new(|cx| SystemLoadCardView::new(self_weak, cx));

        let mut view = Self {
            store,
            agents: AgentRegistry::with_builtins(),
            _telemetry_providers: telemetry_providers,
            git_watcher,
            _sys_monitor: sys_monitor,
            projects,
            sessions,
            terminals: HashMap::new(),
            git_statuses: HashMap::new(),
            telemetry: TelemetryRingBuffer::new(60),
            active_usage: UsageTelemetrySnapshot::default(),
            active_project_id,
            active_session_id,
            mode: ViewportMode::Terminal,
            diff_mode: DiffDisplayMode::Unified,
            matrix_cols: 2,
            sidebar_collapsed: false,
            sidebar_width,
            selected_diff_file_idx: 0,
            pending_focus_terminal: true,
            agent_picker_target: None,
            ephemeral_collapsed: false,
            promote_session_id: None,
            new_session_use_worktree: false,
            new_session_name_input: None,
            pending_clear_new_session_name: false,
            rename_session_id: None,
            rename_input: None,
            pending_rename_prefill: None,
            confirm_close_session_id: None,
            close_confirm_selected_action: 1,
            modal_focus_handle: cx.focus_handle(),
            pending_focus_modal: false,
            unread_sessions: HashSet::new(),
            session_task_trackers: HashMap::new(),
            show_about_modal: false,
            show_gemini_bridge_modal: false,
            gemini_bridge_selected_action: 0,
            gemini_app_installed: false,
            gemini_handoff_opts: HandoffOptions::default(),
            toast_message: None,
            toast_expires_at_ms: 0,
            glare_phase: 0.0,
            titlebar_glow,
            brand_glare,
            weather_fx,
            load_chart,
            last_parsed_terminal_gen: None,
            last_attention_gen: HashMap::new(),
            project_drop_slot: None,
            session_drop_slot: None,
        };

        // 启动时在后台清理上次异常退出遗留的旧临时沙盒目录
        std::thread::spawn(cleanup_stale_scratch_dirs);

        // 后台异步探测本机 Gemini.app，不阻塞主线程启动
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let installed = cx
                .background_executor()
                .spawn(async { is_gemini_app_installed() })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.gemini_app_installed = installed;
                cx.notify();
            });
        })
        .detach();

        // 仅在 About 弹层打开时推进星轨相位；关闭时完全不触发根视图重绘
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            let about_open = this
                .read_with(cx, |view, _| view.show_about_modal)
                .unwrap_or(false);
            let wait = if about_open {
                Duration::from_millis(50)
            } else {
                Duration::from_millis(250)
            };
            cx.background_executor().timer(wait).await;
            let res = this.update(cx, |view, cx| {
                if view.show_about_modal {
                    view.glare_phase = (view.glare_phase + 0.085) % (std::f32::consts::TAU * 64.0);
                    cx.notify();
                }
            });
            if res.is_err() {
                break;
            }
        })
        .detach();

        if let Some(sid) = view.active_session_id.clone() {
            view.ensure_terminal_for_session(&sid, None, cx);
        }

        view
    }

    fn refresh_session_statuses(
        &mut self,
        active_parents: &HashSet<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        let now_ms = Utc::now().timestamp_millis();
        let active_sid = self.active_session_id.as_deref();
        let mut any_changed = false;
        let mut exited_ephemeral_ids = Vec::new();

        for session in &mut self.sessions {
            let Some(term_entity) = self.terminals.get(&session.id) else {
                continue;
            };
            let st = term_entity.read(cx).terminal_state();
            let probe = SessionActivityProbe {
                pty_alive: st.is_alive(),
                root_pid: st.pid(),
                last_output_ms: st.last_output_ms(),
                now_ms,
                log_event_ms: None,
            };
            let tracker = self
                .session_task_trackers
                .entry(session.id.clone())
                .or_insert(SessionTaskTracker {
                    spawned_at_ms: now_ms,
                    running_since_ms: None,
                    last_notified_ms: 0,
                    consecutive_busy_child_hits: 0,
                    last_running_signal_ms: 0,
                });
            let mut next_status = evaluate_session_status_with_hysteresis(
                session.status,
                probe,
                active_parents,
                &mut tracker.consecutive_busy_child_hits,
                &mut tracker.last_running_signal_ms,
            );
            if next_status == SessionStatus::Ready {
                let cur_gen = st.generation();
                let needs_attention = match self.last_attention_gen.get(&session.id) {
                    Some(&(cached_gen, cached_val)) if cached_gen == cur_gen => cached_val,
                    _ => {
                        let detected = detect_needs_attention(&st.visible_text());
                        self.last_attention_gen
                            .insert(session.id.clone(), (cur_gen, detected));
                        detected
                    }
                };
                if needs_attention {
                    next_status = SessionStatus::NeedsAttention;
                }
            }

            let run_duration_ms = if next_status == SessionStatus::Running {
                tracker.running_since_ms.get_or_insert(now_ms);
                0
            } else {
                tracker
                    .running_since_ms
                    .take()
                    .map(|start| now_ms.saturating_sub(start))
                    .unwrap_or(0)
            };

            if next_status != session.status {
                let prev = session.status;
                session.status = next_status;
                session.updated_at = Utc::now();
                any_changed = true;

                if session.ephemeral && next_status == SessionStatus::Exited {
                    exited_ephemeral_ids.push(session.id.clone());
                    continue;
                }

                let is_focused_session =
                    self.mode == ViewportMode::Terminal && active_sid == Some(session.id.as_str());
                let past_startup_grace =
                    now_ms.saturating_sub(tracker.spawned_at_ms) >= SESSION_STARTUP_GRACE_MS;
                let cooldown_ok =
                    now_ms.saturating_sub(tracker.last_notified_ms) >= NOTIFICATION_COOLDOWN_MS;

                // 仅在「需要人工介入」或「真实长任务执行完成（连续运行 >= 6s 且过启动保护期）」时通知，
                // 普通 Ready/Running 短时抖动绝不发声也不亮红点。
                let notify_reason = if next_status == SessionStatus::NeedsAttention
                    && prev != SessionStatus::NeedsAttention
                {
                    Some(NotificationReason::NeedsAttention)
                } else if prev == SessionStatus::Running
                    && next_status == SessionStatus::Ready
                    && past_startup_grace
                    && run_duration_ms >= MIN_TASK_RUN_DURATION_MS
                {
                    Some(NotificationReason::TaskCompleted)
                } else {
                    None
                };

                if let Some(reason) = notify_reason {
                    if !is_focused_session {
                        self.unread_sessions.insert(session.id.clone());
                    }
                    if cooldown_ok {
                        tracker.last_notified_ms = now_ms;
                        play_soft_notification_sound(reason);
                    }
                }
            }
        }
        if !exited_ephemeral_ids.is_empty() {
            for sid in exited_ephemeral_ids {
                self.destroy_session_immediately(&sid, cx);
            }
            self.show_toast("临时会话已退出并清理沙盒目录", 2800, cx);
            any_changed = true;
        }
        any_changed
    }

    /// 调整 Matrix 模式下各终端格的刷新周期（聚焦格 16ms 高刷，非聚焦格 64ms 降频）。
    pub fn apply_matrix_throttling(&self, cx: &App) {
        let active_sid = self.active_session_id.as_deref();
        for (sid, term) in &self.terminals {
            let interval = if self.mode == ViewportMode::Matrix && active_sid != Some(sid.as_str())
            {
                64
            } else {
                16
            };
            term.read(cx).set_frame_interval_ms(interval);
        }
    }

    pub fn ensure_terminal_for_session(
        &mut self,
        session_id: &str,
        resume_id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalView>> {
        if resume_id.is_none()
            && let Some(existing) = self.terminals.get(session_id)
        {
            return Some(existing.clone());
        }
        let session = self.sessions.iter().find(|s| s.id == session_id)?;
        let cwd = session
            .worktree_path
            .clone()
            .or_else(|| session.scratch_dir.clone())
            .or_else(|| {
                self.projects
                    .iter()
                    .find(|p| p.id == session.project_id)
                    .map(|p| p.path.clone())
            })
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));

        let adapter = self.agents.get(session.agent);
        let cfg = adapter.build_pty_config(
            cwd,
            120,
            36,
            resume_id,
            session.model.as_deref(),
            Vec::new(),
        );

        let term_entity =
            cx.new(|cx| TerminalView::spawn(cfg, cx).expect("failed to spawn terminal view"));
        self.session_task_trackers.insert(
            session_id.to_string(),
            SessionTaskTracker {
                spawned_at_ms: Utc::now().timestamp_millis(),
                running_since_ms: None,
                last_notified_ms: 0,
                consecutive_busy_child_hits: 0,
                last_running_signal_ms: 0,
            },
        );
        if let Some(old) = self
            .terminals
            .insert(session_id.to_string(), term_entity.clone())
        {
            old.read(cx).shutdown();
        }
        Some(term_entity)
    }

    pub fn active_terminal(&self) -> Option<Entity<TerminalView>> {
        let sid = self.active_session_id.as_deref()?;
        self.terminals.get(sid).cloned()
    }

    pub fn shutdown_all_terminals(&self, cx: &App) {
        for term in self.terminals.values() {
            term.read(cx).shutdown();
        }
        for s in &self.sessions {
            if s.ephemeral
                && let Some(ref dir) = s.scratch_dir
            {
                let _ = remove_scratch_dir(dir);
            }
        }
    }

    pub fn active_project(&self) -> Option<&Project> {
        let id = self.active_project_id.as_deref()?;
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn active_session(&self) -> Option<&Session> {
        let id = self.active_session_id.as_deref()?;
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn active_git_status(&self) -> Option<&GitRepoStatus> {
        let id = self.active_project_id.as_deref()?;
        self.git_statuses.get(id)
    }

    pub fn running_session_count(&self) -> usize {
        self.sessions
            .iter()
            .filter(|s| s.status == SessionStatus::Running)
            .count()
    }

    pub fn open_add_project_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择本地项目目录".into()),
        });

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |view, cx| {
                    view.add_project_path(path, cx);
                });
            }
        })
        .detach();
    }

    pub fn add_project_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Ok(proj) = self.store.add_project(&path) {
            self.git_watcher
                .watch_project(proj.id.clone(), proj.path.clone());
            self.active_project_id = Some(proj.id.clone());
            self.projects = self.store.list_projects().unwrap_or_default();
            cx.notify();
        }
    }

    pub fn remove_project(&mut self, project_id: &str, cx: &mut Context<Self>) {
        self.git_watcher.unwatch_project(project_id.to_string());
        let victim_ids: Vec<String> = self
            .sessions
            .iter()
            .filter(|s| s.project_id == project_id)
            .map(|s| s.id.clone())
            .collect();
        for sid in victim_ids {
            if let Some(term) = self.terminals.remove(&sid) {
                term.read(cx).shutdown();
            }
        }
        let _ = self.store.remove_project(project_id);
        self.git_statuses.remove(project_id);
        let ephemeral_sessions: Vec<Session> = self
            .sessions
            .iter()
            .filter(|s| s.ephemeral)
            .cloned()
            .collect();
        self.projects = self.store.list_projects().unwrap_or_default();
        let mut sessions = self.store.list_sessions().unwrap_or_default();
        for s in ephemeral_sessions.into_iter().rev() {
            sessions.insert(0, s);
        }
        self.sessions = sessions;
        if self.active_project_id.as_deref() == Some(project_id) {
            self.active_project_id = self.projects.first().map(|p| p.id.clone());
            self.active_session_id = self.sessions.first().map(|s| s.id.clone());
        }
        cx.notify();
    }

    pub fn toggle_pin_project(&mut self, project_id: &str, cx: &mut Context<Self>) {
        if let Some(p) = self.projects.iter().find(|p| p.id == project_id) {
            let next = !p.pinned;
            let _ = self.store.set_project_pinned(project_id, next);
            self.projects = self.store.list_projects().unwrap_or_default();
            cx.notify();
        }
    }

    pub fn set_project_drop_slot(&mut self, slot: Option<usize>, cx: &mut Context<Self>) {
        if self.project_drop_slot != slot {
            self.project_drop_slot = slot;
            cx.notify();
        }
    }

    pub fn set_session_drop_slot(
        &mut self,
        slot: Option<(Option<String>, usize)>,
        cx: &mut Context<Self>,
    ) {
        if self.session_drop_slot != slot {
            self.session_drop_slot = slot;
            cx.notify();
        }
    }

    /// 按间隔槽位拖拽重排项目顺序（slot 范围 0..=projects.len()，跨置顶分组时同步置顶状态并持久化）。
    pub fn reorder_project_to_slot(
        &mut self,
        from_id: &str,
        target_slot: usize,
        cx: &mut Context<Self>,
    ) {
        self.project_drop_slot = None;
        let Some(from_idx) = self.projects.iter().position(|p| p.id == from_id) else {
            cx.notify();
            return;
        };
        let clamped_slot = target_slot.min(self.projects.len());
        if clamped_slot == from_idx || clamped_slot == from_idx + 1 {
            cx.notify();
            return;
        }
        let prev_pinned = clamped_slot
            .checked_sub(1)
            .and_then(|i| self.projects.get(i))
            .map(|p| p.pinned);
        let next_pinned = self.projects.get(clamped_slot).map(|p| p.pinned);
        let mut item = self.projects.remove(from_idx);
        match (prev_pinned, next_pinned) {
            (Some(a), Some(b)) if a == b => item.pinned = a,
            (None, Some(b)) => item.pinned = b,
            (Some(a), None) => item.pinned = a,
            _ => {}
        }
        let insert_idx = if from_idx < clamped_slot {
            clamped_slot - 1
        } else {
            clamped_slot
        }
        .min(self.projects.len());
        self.projects.insert(insert_idx, item);
        for (i, p) in self.projects.iter_mut().enumerate() {
            p.sort_order = i as i64;
        }
        let _ = self.store.save_project_order(&self.projects);
        cx.notify();
    }

    /// 切换单个会话的置顶状态，置顶会话自动浮到所属项目顶部并持久化。
    pub fn toggle_pin_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let Some(pos) = self.sessions.iter().position(|s| s.id == session_id) else {
            return;
        };
        let next_pinned = !self.sessions[pos].pinned;
        self.sessions[pos].pinned = next_pinned;
        self.sessions.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| a.sort_order.cmp(&b.sort_order))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        for (i, s) in self.sessions.iter_mut().enumerate() {
            s.sort_order = i as i64;
        }
        let _ = self.store.set_session_pinned(session_id, next_pinned);
        let _ = self.store.save_session_order(&self.sessions);
        cx.notify();
    }

    /// 同分组内按间隔槽位拖拽重排会话顺序（group_project_id: None=临时会话, Some(pid)=对应项目）。
    pub fn reorder_session_to_slot(
        &mut self,
        from_id: &str,
        group_project_id: Option<&str>,
        target_slot: usize,
        cx: &mut Context<Self>,
    ) {
        self.session_drop_slot = None;
        let group_indices: Vec<usize> = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| match group_project_id {
                None => s.ephemeral,
                Some(pid) => !s.ephemeral && s.project_id == pid,
            })
            .map(|(i, _)| i)
            .collect();
        let Some(from_pos) = group_indices
            .iter()
            .position(|&idx| self.sessions[idx].id == from_id)
        else {
            cx.notify();
            return;
        };
        let clamped_slot = target_slot.min(group_indices.len());
        if clamped_slot == from_pos || clamped_slot == from_pos + 1 {
            cx.notify();
            return;
        }
        let prev_pinned = clamped_slot
            .checked_sub(1)
            .and_then(|i| group_indices.get(i))
            .map(|&idx| self.sessions[idx].pinned);
        let next_pinned = group_indices
            .get(clamped_slot)
            .map(|&idx| self.sessions[idx].pinned);
        let mut group_items: Vec<Session> = group_indices
            .iter()
            .map(|&idx| self.sessions[idx].clone())
            .collect();
        let mut item = group_items.remove(from_pos);
        match (prev_pinned, next_pinned) {
            (Some(a), Some(b)) if a == b => item.pinned = a,
            (None, Some(b)) => item.pinned = b,
            (Some(a), None) => item.pinned = a,
            _ => {}
        }
        let insert_pos = if from_pos < clamped_slot {
            clamped_slot - 1
        } else {
            clamped_slot
        }
        .min(group_items.len());
        group_items.insert(insert_pos, item);
        for (slot_idx, item) in group_indices.into_iter().zip(group_items) {
            self.sessions[slot_idx] = item;
        }
        for (i, s) in self.sessions.iter_mut().enumerate() {
            s.sort_order = i as i64;
        }
        let _ = self.store.save_session_order(&self.sessions);
        cx.notify();
    }

    pub fn toggle_collapse_project(&mut self, project_id: &str, cx: &mut Context<Self>) {
        if let Some(p) = self.projects.iter_mut().find(|p| p.id == project_id) {
            p.collapsed = !p.collapsed;
            let _ = self.store.set_project_collapsed(project_id, p.collapsed);
            cx.notify();
        }
    }

    pub fn toggle_collapse_ephemeral(&mut self, cx: &mut Context<Self>) {
        self.ephemeral_collapsed = !self.ephemeral_collapsed;
        cx.notify();
    }

    pub fn open_agent_picker(&mut self, project_id: &str, cx: &mut Context<Self>) {
        self.confirm_close_session_id = None;
        self.rename_session_id = None;
        self.promote_session_id = None;
        self.show_about_modal = false;
        self.show_gemini_bridge_modal = false;
        self.agent_picker_target = Some(AgentPickerTarget::Project(project_id.to_string()));
        self.pending_clear_new_session_name = true;
        self.pending_focus_modal = true;
        cx.notify();
    }

    pub fn open_ephemeral_agent_picker(&mut self, cx: &mut Context<Self>) {
        self.confirm_close_session_id = None;
        self.rename_session_id = None;
        self.promote_session_id = None;
        self.show_about_modal = false;
        self.show_gemini_bridge_modal = false;
        self.agent_picker_target = Some(AgentPickerTarget::Ephemeral);
        self.pending_clear_new_session_name = true;
        self.pending_focus_modal = true;
        cx.notify();
    }

    pub fn open_rename_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let Some(sess) = self.sessions.iter().find(|s| s.id == session_id) else {
            return;
        };
        self.agent_picker_target = None;
        self.promote_session_id = None;
        self.confirm_close_session_id = None;
        self.show_about_modal = false;
        self.show_gemini_bridge_modal = false;
        self.rename_session_id = Some(session_id.to_string());
        self.pending_rename_prefill = Some(sess.title.clone());
        cx.notify();
    }

    pub fn confirm_rename_session(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.rename_session_id.take() else {
            return;
        };
        let new_title = self
            .rename_input
            .as_ref()
            .map(|inp| inp.read(cx).value().trim().to_string())
            .unwrap_or_default();
        if !new_title.is_empty()
            && let Some(sess) = self.sessions.iter_mut().find(|s| s.id == sid)
        {
            sess.title = new_title;
            sess.updated_at = Utc::now();
            let _ = self.store.upsert_session(sess);
        }
        self.pending_rename_prefill = None;
        self.pending_focus_modal = false;
        self.pending_focus_terminal = true;
        cx.notify();
    }

    pub fn open_about_modal(&mut self, cx: &mut Context<Self>) {
        self.agent_picker_target = None;
        self.promote_session_id = None;
        self.rename_session_id = None;
        self.confirm_close_session_id = None;
        self.show_gemini_bridge_modal = false;
        self.show_about_modal = true;
        self.pending_focus_modal = true;
        cx.notify();
    }

    pub fn toggle_gemini_bridge_modal(&mut self, cx: &mut Context<Self>) {
        if self.show_gemini_bridge_modal {
            self.dismiss_modals(cx);
            return;
        }
        self.agent_picker_target = None;
        self.promote_session_id = None;
        self.rename_session_id = None;
        self.confirm_close_session_id = None;
        self.show_about_modal = false;
        self.show_gemini_bridge_modal = true;
        self.gemini_bridge_selected_action = 0;
        self.pending_focus_modal = true;
        cx.notify();
    }

    pub fn cycle_gemini_bridge_action(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.gemini_bridge_selected_action =
            ((self.gemini_bridge_selected_action as isize + delta).rem_euclid(3)) as usize;
        cx.notify();
    }

    pub fn confirm_gemini_bridge_action(&mut self, cx: &mut Context<Self>) {
        match self.gemini_bridge_selected_action {
            0 => self.copy_context_and_open_gemini(cx),
            1 => self.launch_gemini_only(cx),
            2 => self.snap_gemini_side_by_side(cx),
            _ => self.copy_context_and_open_gemini(cx),
        }
    }

    pub fn toggle_gemini_opt(&mut self, idx: u8, cx: &mut Context<Self>) {
        match idx {
            0 => self.gemini_handoff_opts.include_git_summary = !self.gemini_handoff_opts.include_git_summary,
            1 => self.gemini_handoff_opts.include_diff = !self.gemini_handoff_opts.include_diff,
            2 => self.gemini_handoff_opts.include_terminal_tail = !self.gemini_handoff_opts.include_terminal_tail,
            _ => {}
        }
        cx.notify();
    }

    pub fn show_toast(&mut self, message: impl Into<String>, duration_ms: i64, cx: &mut Context<Self>) {
        self.toast_message = Some(message.into());
        self.toast_expires_at_ms = Utc::now().timestamp_millis() + duration_ms;
        cx.notify();
    }

    fn build_current_handoff(&self, cx: &App) -> Option<(PathBuf, String)> {
        let sess = self.active_session();
        let (project_name, project_path) = if let Some(proj) = self.active_project() {
            (proj.name.clone(), proj.path.clone())
        } else if let Some(s) = sess
            && s.ephemeral
            && let Some(ref dir) = s.scratch_dir
        {
            ("临时沙盒".to_string(), dir.clone())
        } else {
            return None;
        };
        let terminal_text = self
            .active_terminal()
            .map(|t| t.read(cx).terminal_state().visible_text());
        let ctx = HandoffContext {
            project_name,
            project_path: project_path.clone(),
            git_status: self.active_git_status().cloned(),
            session_title: sess.map(|s| s.title.clone()),
            agent_name: sess.map(|s| s.agent.display_name().to_string()),
            worktree_path: sess.and_then(|s| s.worktree_path.clone()),
            terminal_text,
        };
        let md = build_handoff_markdown(&ctx, &self.gemini_handoff_opts);
        Some((project_path, md))
    }

    pub fn launch_gemini_only(&mut self, cx: &mut Context<Self>) {
        self.dismiss_modals(cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async { launch_or_focus_gemini_app() })
                .await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(()) => view.show_toast("已唤起原生 Gemini App", 2600, cx),
                Err(e) => view.show_toast(format!("唤起失败：{e}"), 4000, cx),
            });
        })
        .detach();
    }

    pub fn copy_context_and_open_gemini(&mut self, cx: &mut Context<Self>) {
        let Some((_, md)) = self.build_current_handoff(cx) else {
            self.show_toast("请先选择一个本地项目再交接上下文", 3000, cx);
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(md));
        self.dismiss_modals(cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async { launch_or_focus_gemini_app() })
                .await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(()) => view.show_toast("已复制上下文并切至 Gemini App（按 ⌘V 粘贴）", 3600, cx),
                Err(e) => view.show_toast(format!("已复制上下文，但唤起失败：{e}"), 4500, cx),
            });
        })
        .detach();
    }


    pub fn snap_gemini_side_by_side(&mut self, cx: &mut Context<Self>) {
        self.dismiss_modals(cx);
        #[cfg(target_os = "macos")]
        {
            let right_rect = match crate::macos_window::snap_agentone_left_half() {
                Ok(r) => r,
                Err(err) => {
                    self.show_toast(format!("Agentone 分屏失败：{err}"), 4500, cx);
                    return;
                }
            };
            // 若尚未授信，在主线程弹出系统「辅助功能」授权引导
            let _ = crate::macos_window::check_accessibility_trusted(true);
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let outcome = cx
                    .background_executor()
                    .spawn(async move {
                        crate::macos_window::snap_gemini_to_ax_rect(GEMINI_BUNDLE_ID, right_rect)
                    })
                    .await;
                let _ = this.update(cx, |view, cx| match outcome {
                    crate::macos_window::GeminiSnapResult::Snapped => {
                        view.show_toast("已与 Gemini App 左右对半分屏 (50 / 50)", 3200, cx)
                    }
                    crate::macos_window::GeminiSnapResult::NeedsAccessibilityPermission => {
                        view.show_toast(
                            "Agentone 已贴左半屏；请先在「系统设置 → 隐私与安全性 → 辅助功能」移除旧 Agentone 后重新勾选，再点一次分屏",
                            6500,
                            cx,
                        )
                    }
                    crate::macos_window::GeminiSnapResult::GeminiNotRunning => view.show_toast(
                        "Agentone 已贴左半屏并启动 Gemini，窗口就绪后再点一次分屏即可",
                        3800,
                        cx,
                    ),
                    crate::macos_window::GeminiSnapResult::Failed(e) => {
                        view.show_toast(format!("Agentone 已贴左半屏，但 {e}"), 5000, cx)
                    }
                });
            })
            .detach();
        }
    }

    pub fn toggle_new_session_worktree(&mut self, cx: &mut Context<Self>) {
        self.new_session_use_worktree = !self.new_session_use_worktree;
        cx.notify();
    }

    pub fn dismiss_modals(&mut self, cx: &mut Context<Self>) {
        if self.agent_picker_target.is_some()
            || self.promote_session_id.is_some()
            || self.confirm_close_session_id.is_some()
            || self.rename_session_id.is_some()
            || self.show_about_modal
            || self.show_gemini_bridge_modal
        {
            self.agent_picker_target = None;
            self.promote_session_id = None;
            self.confirm_close_session_id = None;
            self.rename_session_id = None;
            self.pending_rename_prefill = None;
            self.show_about_modal = false;
            self.show_gemini_bridge_modal = false;
            self.pending_focus_modal = false;
            self.pending_focus_terminal = true;
            cx.notify();
        }
    }

    pub fn create_session_for_project(
        &mut self,
        project_id: &str,
        agent: AgentKind,
        cx: &mut Context<Self>,
    ) {
        let adapter = self.agents.get(agent);
        let now = Utc::now();
        let full_id = uuid::Uuid::new_v4().to_string();
        let short_id: String = full_id.chars().take(8).collect();
        let proj_name = self
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .map(|p| p.name.clone())
            .unwrap_or_default();

        // 优先使用用户在新建面板输入的自定义名称；留空则使用语义默认名（首条提问后自动提炼）
        let custom_title = self
            .new_session_name_input
            .as_ref()
            .map(|inp| inp.read(cx).value().trim().to_string())
            .filter(|s| !s.is_empty());
        let title = custom_title
            .unwrap_or_else(|| default_session_title(agent, &proj_name, self.new_session_use_worktree));

        // 可选 Git Worktree 隔离（同仓多 Agent 并行互不干扰）
        let worktree_path = if self.new_session_use_worktree {
            self.projects
                .iter()
                .find(|p| p.id == project_id)
                .and_then(|p| create_session_worktree(&p.path, &short_id).ok())
        } else {
            None
        };

        let session = Session {
            id: full_id.clone(),
            project_id: project_id.to_string(),
            agent,
            title,
            model: adapter.default_model().map(ToString::to_string),
            status: SessionStatus::Running,
            pinned: false,
            sort_order: 0,
            worktree_path,
            ephemeral: false,
            scratch_dir: None,
            created_at: now,
            updated_at: now,
        };
        let _ = self.store.upsert_session(&session);
        self.agent_picker_target = None;
        self.pending_focus_modal = false;
        self.active_project_id = Some(project_id.to_string());
        self.active_session_id = Some(full_id.clone());
        self.active_usage = UsageTelemetrySnapshot::default();
        self.mode = ViewportMode::Terminal;
        let insert_pos = self
            .sessions
            .iter()
            .position(|s| !s.pinned)
            .unwrap_or(self.sessions.len());
        self.sessions.insert(insert_pos, session);
        for (i, s) in self.sessions.iter_mut().enumerate() {
            s.sort_order = i as i64;
        }
        let _ = self.store.save_session_order(&self.sessions);
        self.ensure_terminal_for_session(&full_id, None, cx);
        self.apply_matrix_throttling(cx);
        self.pending_focus_terminal = true;
        cx.notify();
    }

    pub fn create_ephemeral_session(&mut self, agent: AgentKind, cx: &mut Context<Self>) {
        let adapter = self.agents.get(agent);
        let now = Utc::now();
        let full_id = uuid::Uuid::new_v4().to_string();
        let short_id: String = full_id.chars().take(8).collect();

        let scratch_dir = match create_scratch_dir(&short_id) {
            Ok(dir) => dir,
            Err(e) => {
                self.agent_picker_target = None;
                self.pending_focus_modal = false;
                self.show_toast(format!("创建临时沙盒目录失败：{e}"), 3500, cx);
                return;
            }
        };

        let custom_title = self
            .new_session_name_input
            .as_ref()
            .map(|inp| inp.read(cx).value().trim().to_string())
            .filter(|s| !s.is_empty());
        let title = custom_title.unwrap_or_else(|| default_ephemeral_session_title(agent));

        let session = Session {
            id: full_id.clone(),
            project_id: String::new(),
            agent,
            title,
            model: adapter.default_model().map(ToString::to_string),
            status: SessionStatus::Running,
            pinned: false,
            sort_order: 0,
            worktree_path: None,
            ephemeral: true,
            scratch_dir: Some(scratch_dir),
            created_at: now,
            updated_at: now,
        };

        self.agent_picker_target = None;
        self.ephemeral_collapsed = false;
        self.pending_focus_modal = false;
        self.active_project_id = None;
        self.active_session_id = Some(full_id.clone());
        self.active_usage = UsageTelemetrySnapshot::default();
        self.mode = ViewportMode::Terminal;
        self.sessions.insert(0, session);
        self.ensure_terminal_for_session(&full_id, None, cx);
        self.apply_matrix_throttling(cx);
        self.pending_focus_terminal = true;
        cx.notify();
    }

    pub fn request_close_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        self.agent_picker_target = None;
        self.promote_session_id = None;
        self.show_about_modal = false;
        self.show_gemini_bridge_modal = false;
        self.confirm_close_session_id = Some(session_id.to_string());
        self.close_confirm_selected_action = 1;
        self.pending_focus_modal = true;
        cx.notify();
    }

    pub fn cycle_close_confirm_action(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.close_confirm_selected_action =
            ((self.close_confirm_selected_action as isize + delta).rem_euclid(2)) as usize;
        cx.notify();
    }

    pub fn activate_close_confirm_action(&mut self, cx: &mut Context<Self>) {
        match self.close_confirm_selected_action {
            0 => self.dismiss_modals(cx),
            _ => self.confirm_close_session(cx),
        }
    }

    pub fn destroy_session_immediately(&mut self, sid: &str, cx: &mut Context<Self>) {
        if let Some(term) = self.terminals.remove(sid) {
            term.read(cx).shutdown();
        }

        if let Some(sess) = self.sessions.iter().find(|s| s.id == sid) {
            // 若该会话启用了独立 Git Worktree，在后台线程安全清理
            if let Some(wt_path) = sess.worktree_path.clone()
                && let Some(repo_path) = self
                    .projects
                    .iter()
                    .find(|p| p.id == sess.project_id)
                    .map(|p| p.path.clone())
            {
                std::thread::spawn(move || {
                    let _ = remove_session_worktree(&repo_path, &wt_path);
                });
            }
            // 若该会话拥有临时沙盒目录，在后台线程安全清理
            if let Some(scratch) = sess.scratch_dir.clone() {
                std::thread::spawn(move || {
                    let _ = remove_scratch_dir(&scratch);
                });
            }
            if !sess.ephemeral {
                let _ = self.store.delete_session(sid);
            }
        }

        self.unread_sessions.remove(sid);
        self.session_task_trackers.remove(sid);
        self.last_attention_gen.remove(sid);
        self.sessions.retain(|s| s.id != sid);
        if self.confirm_close_session_id.as_deref() == Some(sid) {
            self.confirm_close_session_id = None;
        }
        if self.rename_session_id.as_deref() == Some(sid) {
            self.rename_session_id = None;
        }
        if self.promote_session_id.as_deref() == Some(sid) {
            self.promote_session_id = None;
        }
        if self.active_session_id.as_deref() == Some(sid) {
            if let Some(next_sess) = self.sessions.first().cloned() {
                self.active_session_id = Some(next_sess.id.clone());
                self.active_project_id = if next_sess.ephemeral {
                    None
                } else {
                    Some(next_sess.project_id)
                };
                self.ensure_terminal_for_session(&next_sess.id, None, cx);
            } else {
                self.active_session_id = None;
            }
        }
    }

    pub fn confirm_close_session(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.confirm_close_session_id.take() else {
            return;
        };
        self.destroy_session_immediately(&sid, cx);
        self.pending_focus_terminal = true;
        cx.notify();
    }

    pub fn open_promote_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        if self.projects.is_empty() {
            self.promote_session_to_new_folder(session_id, cx);
            return;
        }
        self.agent_picker_target = None;
        self.confirm_close_session_id = None;
        self.rename_session_id = None;
        self.show_about_modal = false;
        self.show_gemini_bridge_modal = false;
        self.promote_session_id = Some(session_id.to_string());
        self.pending_focus_modal = true;
        cx.notify();
    }

    pub fn promote_session_to_project(
        &mut self,
        session_id: &str,
        project_id: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(proj_name) = self
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .map(|p| p.name.clone())
        else {
            return;
        };
        let Some(sess) = self.sessions.iter_mut().find(|s| s.id == session_id) else {
            self.dismiss_modals(cx);
            return;
        };
        if !sess.ephemeral {
            self.dismiss_modals(cx);
            return;
        }

        let old_scratch = sess.scratch_dir.take();
        sess.ephemeral = false;
        sess.project_id = project_id.to_string();
        sess.updated_at = Utc::now();
        if matches!(sess.title.as_str(), "临时会话" | "临时终端") {
            sess.title = default_session_title(sess.agent, &proj_name, false);
        }
        let _ = self.store.upsert_session(sess);
        let _ = self.store.save_session_order(&self.sessions);

        if let Some(dir) = old_scratch {
            std::thread::spawn(move || {
                remove_scratch_dir_if_empty(&dir);
            });
        }

        self.promote_session_id = None;
        self.active_project_id = Some(project_id.to_string());
        self.pending_focus_modal = false;
        self.pending_focus_terminal = true;
        self.show_toast(format!("已保留为持久会话 · 归入 {proj_name}"), 3200, cx);
    }

    pub fn promote_session_to_new_folder(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let sid = session_id.to_string();
        self.dismiss_modals(cx);
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择要归入的本地项目目录".into()),
        });

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |view, cx| {
                    if let Ok(proj) = view.store.add_project(&path) {
                        view.git_watcher
                            .watch_project(proj.id.clone(), proj.path.clone());
                        view.projects = view.store.list_projects().unwrap_or_default();
                        view.promote_session_to_project(&sid, &proj.id, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn resume_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let short_id = session_id.chars().take(8).collect::<String>();
        self.unread_sessions.remove(session_id);
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            s.status = SessionStatus::Running;
            s.updated_at = Utc::now();
            self.active_project_id = if s.ephemeral {
                None
            } else {
                Some(s.project_id.clone())
            };
            self.active_session_id = Some(s.id.clone());
        }
        self.mode = ViewportMode::Terminal;
        self.ensure_terminal_for_session(session_id, Some(&short_id), cx);
        self.pending_focus_terminal = true;
        cx.notify();
    }

    pub fn select_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.iter().find(|s| s.id == session_id) {
            self.unread_sessions.remove(session_id);
            self.active_project_id = if s.ephemeral {
                None
            } else {
                Some(s.project_id.clone())
            };
            self.active_session_id = Some(s.id.clone());
            self.active_usage = UsageTelemetrySnapshot::default();
            self.mode = ViewportMode::Terminal;
            self.ensure_terminal_for_session(session_id, None, cx);
            self.apply_matrix_throttling(cx);
            self.pending_focus_terminal = true;
            cx.notify();
        }
    }

    pub fn focus_matrix_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.iter().find(|s| s.id == session_id) {
            self.unread_sessions.remove(session_id);
            self.active_project_id = if s.ephemeral {
                None
            } else {
                Some(s.project_id.clone())
            };
            self.active_session_id = Some(s.id.clone());
            self.ensure_terminal_for_session(session_id, None, cx);
            self.apply_matrix_throttling(cx);
            self.pending_focus_terminal = true;
            cx.notify();
        }
    }

    pub fn set_matrix_cols(&mut self, cols: usize, cx: &mut Context<Self>) {
        self.matrix_cols = cols.clamp(2, 3);
        let limit = self.matrix_cols * 2;
        let ids: Vec<String> = self
            .sessions
            .iter()
            .take(limit)
            .map(|s| s.id.clone())
            .collect();
        for id in ids {
            self.ensure_terminal_for_session(&id, None, cx);
        }
        self.apply_matrix_throttling(cx);
        cx.notify();
    }

    pub fn select_relative_session(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.sessions.is_empty() {
            return;
        }
        let cur = self
            .active_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().position(|s| s.id == id))
            .unwrap_or(0);
        let len = self.sessions.len() as isize;
        let next_idx = ((cur as isize + delta).rem_euclid(len)) as usize;
        let next_id = self.sessions[next_idx].id.clone();
        self.select_session(&next_id, cx);
    }

    pub fn open_diff_for_project(&mut self, project_id: &str, cx: &mut Context<Self>) {
        self.active_project_id = Some(project_id.to_string());
        self.selected_diff_file_idx = 0;
        self.mode = ViewportMode::FilesDiff;
        self.git_watcher.refresh_all();
        cx.notify();
    }

    pub fn set_diff_mode(&mut self, mode: DiffDisplayMode, cx: &mut Context<Self>) {
        self.diff_mode = mode;
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: ViewportMode, cx: &mut Context<Self>) {
        self.mode = mode;
        match mode {
            ViewportMode::FilesDiff => self.git_watcher.refresh_all(),
            ViewportMode::Matrix => {
                let limit = self.matrix_cols * 2;
                let ids: Vec<String> = self
                    .sessions
                    .iter()
                    .take(limit)
                    .map(|s| s.id.clone())
                    .collect();
                for id in ids {
                    self.ensure_terminal_for_session(&id, None, cx);
                }
                self.apply_matrix_throttling(cx);
                self.pending_focus_terminal = true;
            }
            ViewportMode::Terminal => {
                self.apply_matrix_throttling(cx);
                self.pending_focus_terminal = true;
            }
            ViewportMode::Dashboard => {}
        }
        cx.notify();
    }

    pub fn toggle_mode(&mut self, target: ViewportMode, cx: &mut Context<Self>) {
        if self.mode == target {
            self.set_mode(ViewportMode::Terminal, cx);
        } else {
            self.set_mode(target, cx);
        }
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }
}

pub fn format_relative_time(dt: DateTime<Utc>) -> String {
    let secs = Utc::now().signed_duration_since(dt).num_seconds().max(0);
    if secs < 60 {
        "刚刚".to_string()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86400)
    }
}
