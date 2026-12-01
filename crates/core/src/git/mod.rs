pub mod worktree;

use crate::model::{ChangedFile, FileChangeKind, GitRepoStatus};
use flume::Sender;
use gix::bstr::ByteSlice;
use notify_debouncer_mini::notify::RecursiveMode;
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, new_debouncer};
use similar::{ChangeTag, TextDiff};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_DIFF_BYTES: usize = 256 * 1024;

/// 纯 Rust（gix + similar）读取仓库当前分支、变更文件与精确增删行数。
pub fn inspect_repo(project_id: &str, repo_path: &Path) -> GitRepoStatus {
    let Ok(repo) = gix::open(repo_path) else {
        return GitRepoStatus::not_a_repo(project_id);
    };

    let branch = match repo.head_name() {
        Ok(Some(name)) => name.shorten().to_str_lossy().into_owned(),
        Ok(None) => repo
            .head_id()
            .map(|id| id.to_hex_with_len(7).to_string())
            .unwrap_or_else(|_| "HEAD".to_string()),
        Err(_) => "HEAD".to_string(),
    };

    let workdir = repo
        .workdir()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| repo_path.to_path_buf());

    let mut file_map: BTreeMap<String, ChangedFile> = BTreeMap::new();

    if let Ok(platform) = repo.status(gix::progress::Discard)
        && let Ok(iter) = platform.into_iter(Vec::new())
    {
        for item in iter.flatten() {
            match item {
                gix::status::Item::IndexWorktree(iw) => match iw {
                    gix::status::index_worktree::Item::Modification {
                        entry,
                        rela_path,
                        status,
                        ..
                    } => {
                        let rel = rela_path.to_str_lossy().into_owned();
                        let old_text = read_blob_text(&repo, entry.id);
                        let disk_path = workdir.join(&rel);
                        let (kind, new_text) = if matches!(
                            status,
                            gix::status::plumbing::index_as_worktree::EntryStatus::Change(
                                gix::status::plumbing::index_as_worktree::Change::Removed
                            )
                        ) || !disk_path.exists()
                        {
                            (FileChangeKind::Deleted, String::new())
                        } else {
                            (FileChangeKind::Modified, read_disk_text(&disk_path))
                        };
                        let (added, deleted, unified_diff) = compute_diff(&old_text, &new_text);
                        file_map.insert(
                            rel.clone(),
                            ChangedFile {
                                path: rel,
                                kind,
                                added,
                                deleted,
                                unified_diff,
                            },
                        );
                    }
                    gix::status::index_worktree::Item::DirectoryContents { entry, .. } => {
                        if matches!(entry.status, gix::dir::entry::Status::Untracked) {
                            let rel = entry.rela_path.to_str_lossy().into_owned();
                            let disk_path = workdir.join(&rel);
                            if disk_path.is_file() {
                                let new_text = read_disk_text(&disk_path);
                                let (added, deleted, unified_diff) = compute_diff("", &new_text);
                                file_map.insert(
                                    rel.clone(),
                                    ChangedFile {
                                        path: rel,
                                        kind: FileChangeKind::Untracked,
                                        added,
                                        deleted,
                                        unified_diff,
                                    },
                                );
                            }
                        }
                    }
                    gix::status::index_worktree::Item::Rewrite {
                        dirwalk_entry, ..
                    } => {
                        let rel = dirwalk_entry.rela_path.to_str_lossy().into_owned();
                        let disk_path = workdir.join(&rel);
                        if disk_path.is_file() {
                            let new_text = read_disk_text(&disk_path);
                            let (added, deleted, unified_diff) = compute_diff("", &new_text);
                            file_map.insert(
                                rel.clone(),
                                ChangedFile {
                                    path: rel,
                                    kind: FileChangeKind::Added,
                                    added,
                                    deleted,
                                    unified_diff,
                                },
                            );
                        }
                    }
                },
                gix::status::Item::TreeIndex(change) => {
                    let rel = change.location().to_str_lossy().into_owned();
                    let disk_path = workdir.join(&rel);
                    let (kind, old_text, new_text) = match change {
                        gix::diff::index::Change::Addition { id, .. } => {
                            let new_t = if disk_path.is_file() {
                                read_disk_text(&disk_path)
                            } else {
                                read_blob_text(&repo, id.into_owned())
                            };
                            (FileChangeKind::Added, String::new(), new_t)
                        }
                        gix::diff::index::Change::Deletion { id, .. } => {
                            let old_t = read_blob_text(&repo, id.into_owned());
                            (FileChangeKind::Deleted, old_t, String::new())
                        }
                        gix::diff::index::Change::Modification {
                            previous_id, id, ..
                        } => {
                            let old_t = read_blob_text(&repo, previous_id.into_owned());
                            let new_t = if disk_path.is_file() {
                                read_disk_text(&disk_path)
                            } else {
                                read_blob_text(&repo, id.into_owned())
                            };
                            (FileChangeKind::Modified, old_t, new_t)
                        }
                        gix::diff::index::Change::Rewrite {
                            source_id, id, ..
                        } => {
                            let old_t = read_blob_text(&repo, source_id.into_owned());
                            let new_t = read_blob_text(&repo, id.into_owned());
                            (FileChangeKind::Modified, old_t, new_t)
                        }
                    };
                    let (added, deleted, unified_diff) = compute_diff(&old_text, &new_text);
                    file_map.insert(
                        rel.clone(),
                        ChangedFile {
                            path: rel,
                            kind,
                            added,
                            deleted,
                            unified_diff,
                        },
                    );
                }
            }
        }
    }

    let files: Vec<ChangedFile> = file_map.into_values().collect();
    let total_added = files.iter().map(|f| f.added).sum();
    let total_deleted = files.iter().map(|f| f.deleted).sum();
    let dirty = !files.is_empty();

    GitRepoStatus {
        project_id: project_id.to_string(),
        is_git_repo: true,
        branch,
        dirty,
        total_added,
        total_deleted,
        files,
    }
}

fn read_blob_text(repo: &gix::Repository, id: gix::ObjectId) -> String {
    let Ok(obj) = repo.find_object(id) else {
        return String::new();
    };
    if obj.data.len() > MAX_DIFF_BYTES || obj.data.contains(&0) {
        return String::new();
    }
    String::from_utf8_lossy(&obj.data).into_owned()
}

fn read_disk_text(path: &Path) -> String {
    let Ok(meta) = std::fs::metadata(path) else {
        return String::new();
    };
    if meta.len() as usize > MAX_DIFF_BYTES {
        return String::new();
    }
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    if bytes.contains(&0) {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// 使用 similar 计算精确的 +added / -deleted 行数与 unified diff 片段。
pub fn compute_diff(old: &str, new: &str) -> (usize, usize, String) {
    let diff = TextDiff::from_lines(old, new);
    let mut added = 0usize;
    let mut deleted = 0usize;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => deleted += 1,
            ChangeTag::Equal => {}
        }
    }
    let unified = diff
        .unified_diff()
        .context_radius(3)
        .header("a", "b")
        .to_string();
    (added, deleted, unified)
}

enum WatchCommand {
    Watch { project_id: String, path: PathBuf },
    Unwatch { project_id: String },
    RefreshAll,
}

/// 后台 Git 文件监听管理器（防抖 250ms，零主线程阻塞）。
pub struct GitWatcher {
    cmd_tx: Sender<WatchCommand>,
}

impl GitWatcher {
    pub fn spawn(status_tx: Sender<GitRepoStatus>) -> Self {
        let (cmd_tx, cmd_rx) = flume::unbounded::<WatchCommand>();

        std::thread::Builder::new()
            .name("git-watcher".to_string())
            .spawn(move || {
                let projects: Arc<Mutex<HashMap<String, PathBuf>>> =
                    Arc::new(Mutex::new(HashMap::new()));
                let projects_cb = Arc::clone(&projects);
                let tx_cb = status_tx.clone();

                let mut debouncer = new_debouncer(
                    Duration::from_millis(250),
                    move |res: DebounceEventResult| {
                        let Ok(batch) = res else { return };
                        let mut dirty_projects: Vec<(String, PathBuf)> = Vec::new();
                        let guard = projects_cb.lock().unwrap();

                        match batch {
                            DebouncedEventBatch::Events(events) => {
                                for ev in events {
                                    let ev_path = &ev.path;
                                    if should_ignore_path(ev_path) {
                                        continue;
                                    }
                                    for (pid, root) in guard.iter() {
                                        if ev_path.starts_with(root)
                                            && !dirty_projects.iter().any(|(id, _)| id == pid)
                                        {
                                            dirty_projects.push((pid.clone(), root.clone()));
                                        }
                                    }
                                }
                            }
                            DebouncedEventBatch::Rescan => {
                                for (pid, root) in guard.iter() {
                                    dirty_projects.push((pid.clone(), root.clone()));
                                }
                            }
                            _ => {}
                        }
                        drop(guard);

                        for (pid, root) in dirty_projects {
                            let st = inspect_repo(&pid, &root);
                            let _ = tx_cb.send(st);
                        }
                    },
                )
                .ok();

                while let Ok(cmd) = cmd_rx.recv() {
                    match cmd {
                        WatchCommand::Watch { project_id, path } => {
                            if let Ok(mut g) = projects.lock() {
                                g.insert(project_id.clone(), path.clone());
                            }
                            if let Some(d) = debouncer.as_mut() {
                                let _ = d.watcher().watch(&path, RecursiveMode::Recursive);
                            }
                            let st = inspect_repo(&project_id, &path);
                            let _ = status_tx.send(st);
                        }
                        WatchCommand::Unwatch { project_id } => {
                            let removed = projects
                                .lock()
                                .ok()
                                .and_then(|mut g| g.remove(&project_id));
                            if let (Some(p), Some(d)) = (removed, debouncer.as_mut()) {
                                let _ = d.watcher().unwatch(&p);
                            }
                        }
                        WatchCommand::RefreshAll => {
                            let snapshot: Vec<(String, PathBuf)> = projects
                                .lock()
                                .map(|g| g.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                                .unwrap_or_default();
                            for (pid, root) in snapshot {
                                let st = inspect_repo(&pid, &root);
                                let _ = status_tx.send(st);
                            }
                        }
                    }
                }
            })
            .expect("failed to spawn git-watcher thread");

        Self { cmd_tx }
    }

    pub fn watch_project(&self, project_id: String, path: PathBuf) {
        let _ = self.cmd_tx.send(WatchCommand::Watch { project_id, path });
    }

    pub fn unwatch_project(&self, project_id: String) {
        let _ = self.cmd_tx.send(WatchCommand::Unwatch { project_id });
    }

    pub fn refresh_all(&self) {
        let _ = self.cmd_tx.send(WatchCommand::RefreshAll);
    }
}

fn should_ignore_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if s.contains("/target/") || s.contains("/node_modules/") {
        return true;
    }
    if s.contains("/.git/") && !s.ends_with("/.git/HEAD") && !s.ends_with("/.git/index") {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use uuid::Uuid;

    #[test]
    fn inspect_real_git_repo_counts_added_deleted_and_branch() {
        let dir = std::env::temp_dir().join(format!("onerust-git-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git command failed");
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        run_git(&["init", "-b", "main"]);
        run_git(&["config", "user.email", "test@onerust.dev"]);
        run_git(&["config", "user.name", "OneRust Test"]);

        std::fs::write(dir.join("hello.rs"), "fn main() {\n    println!(\"v1\");\n}\n").unwrap();
        run_git(&["add", "hello.rs"]);
        run_git(&["commit", "-m", "init"]);

        // 干净状态
        let clean = inspect_repo("p1", &dir);
        assert!(clean.is_git_repo);
        assert_eq!(clean.branch, "main");
        assert!(!clean.dirty);
        assert_eq!(clean.total_added, 0);
        assert_eq!(clean.total_deleted, 0);

        // 修改已有文件 + 新增未跟踪文件
        std::fs::write(
            dir.join("hello.rs"),
            "fn main() {\n    println!(\"v2\");\n    println!(\"extra\");\n}\n",
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "line1\nline2\n").unwrap();

        let dirty = inspect_repo("p1", &dir);
        assert!(dirty.dirty);
        assert_eq!(dirty.files.len(), 2);
        // hello.rs: -1 +2; notes.txt: +2
        assert_eq!(dirty.total_added, 4);
        assert_eq!(dirty.total_deleted, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
