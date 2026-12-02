use crate::model::{AgentKind, Project, Session, SessionStatus};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// 本地 SQLite 持久化仓库（存储项目、会话元数据与 UI 偏好）。
pub struct WorkbenchStore {
    conn: Connection,
}

impl WorkbenchStore {
    /// 打开或创建默认 macOS 应用数据目录中的 SQLite 数据库（自动兼容并迁移旧版 OneRust 数据）。
    pub fn open_default() -> Result<Self> {
        let app_support = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("Library")
            .join("Application Support");
        let base = app_support.join("Agentone");
        std::fs::create_dir_all(&base)
            .with_context(|| format!("failed to create data dir {}", base.display()))?;
        let db_path = base.join("workbench.db");
        if !db_path.exists() {
            let legacy_db = app_support.join("OneRust").join("workbench.db");
            if legacy_db.exists() {
                let _ = std::fs::copy(&legacy_db, &db_path);
            }
        }
        Self::open(db_path)
    }

    /// 打开指定路径的 SQLite 数据库。
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path.as_ref())
            .with_context(|| format!("failed to open sqlite db {}", path.as_ref().display()))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    /// 内存数据库（专供单元测试）。
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                pinned INTEGER NOT NULL DEFAULT 0,
                collapsed INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                agent TEXT NOT NULL,
                title TEXT NOT NULL,
                model TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                worktree_path TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS ui_prefs (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        // 兼容旧版数据库：增量补齐 sort_order / pinned 列（已存在时安全忽略）
        let _ = self.conn.execute(
            "ALTER TABLE projects ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = self.conn.execute(
            "ALTER TABLE sessions ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = self.conn.execute(
            "ALTER TABLE sessions ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            [],
        );
        Ok(())
    }

    /// 列出所有项目（置顶优先，按自定义拖拽排序升序，再按创建时间升序）。
    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, pinned, collapsed, sort_order, created_at
             FROM projects
             ORDER BY pinned DESC, sort_order ASC, created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let path: String = row.get(2)?;
            let pinned: i64 = row.get(3)?;
            let collapsed: i64 = row.get(4)?;
            let sort_order: i64 = row.get(5)?;
            let created_str: String = row.get(6)?;
            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(Project {
                id,
                name,
                path: PathBuf::from(path),
                pinned: pinned != 0,
                collapsed: collapsed != 0,
                sort_order,
                created_at,
            })
        })?;
        let mut projects = Vec::new();
        for row in rows {
            projects.push(row?);
        }
        Ok(projects)
    }

    /// 添加本地项目目录；若路径已存在则返回已有项目记录。
    pub fn add_project(&self, path: impl AsRef<Path>) -> Result<Project> {
        let canonical = path
            .as_ref()
            .canonicalize()
            .unwrap_or_else(|_| path.as_ref().to_path_buf());
        let path_str = canonical.to_string_lossy().to_string();

        if let Some(existing) = self.find_project_by_path(&path_str)? {
            return Ok(existing);
        }

        let name = canonical
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| path_str.clone());

        let next_order: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM projects",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            path: canonical,
            pinned: false,
            collapsed: false,
            sort_order: next_order,
            created_at: Utc::now(),
        };

        self.conn.execute(
            "INSERT INTO projects (id, name, path, pinned, collapsed, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                project.id,
                project.name,
                path_str,
                i64::from(project.pinned),
                i64::from(project.collapsed),
                project.sort_order,
                project.created_at.to_rfc3339(),
            ],
        )?;
        Ok(project)
    }

    fn find_project_by_path(&self, path_str: &str) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, pinned, collapsed, sort_order, created_at
             FROM projects WHERE path = ?1",
        )?;
        let res = stmt
            .query_row(params![path_str], |row| {
                let created_str: String = row.get(6)?;
                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());
                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    path: PathBuf::from(row.get::<_, String>(2)?),
                    pinned: row.get::<_, i64>(3)? != 0,
                    collapsed: row.get::<_, i64>(4)? != 0,
                    sort_order: row.get(5)?,
                    created_at,
                })
            })
            .optional()?;
        Ok(res)
    }

    pub fn remove_project(&self, project_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![project_id])?;
        Ok(())
    }

    pub fn set_project_pinned(&self, project_id: &str, pinned: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET pinned = ?1 WHERE id = ?2",
            params![i64::from(pinned), project_id],
        )?;
        Ok(())
    }

    pub fn set_project_collapsed(&self, project_id: &str, collapsed: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET collapsed = ?1 WHERE id = ?2",
            params![i64::from(collapsed), project_id],
        )?;
        Ok(())
    }

    /// 批量保存项目的置顶状态与拖拽排序顺序。
    pub fn save_project_order(&self, projects: &[Project]) -> Result<()> {
        for (idx, p) in projects.iter().enumerate() {
            self.conn.execute(
                "UPDATE projects SET pinned = ?1, sort_order = ?2 WHERE id = ?3",
                params![i64::from(p.pinned), idx as i64, p.id],
            )?;
        }
        Ok(())
    }

    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, agent, title, model, pinned, sort_order, worktree_path, created_at, updated_at
             FROM sessions
             ORDER BY pinned DESC, sort_order ASC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let created_str: String = row.get(8)?;
            let updated_str: String = row.get(9)?;
            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let wt: Option<String> = row.get(7)?;
            Ok(Session {
                id: row.get(0)?,
                project_id: row.get(1)?,
                agent: AgentKind::from_db_str(&row.get::<_, String>(2)?),
                title: row.get(3)?,
                model: row.get(4)?,
                status: SessionStatus::Ready,
                pinned: row.get::<_, i64>(5)? != 0,
                sort_order: row.get(6)?,
                worktree_path: wt.map(PathBuf::from),
                ephemeral: false,
                scratch_dir: None,
                created_at,
                updated_at,
            })
        })?;
        let mut sessions = Vec::new();
        for row in rows {
            sessions.push(row?);
        }
        Ok(sessions)
    }

    pub fn upsert_session(&self, session: &Session) -> Result<()> {
        if session.ephemeral {
            return Ok(());
        }
        let wt = session
            .worktree_path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        self.conn.execute(
            "INSERT INTO sessions (id, project_id, agent, title, model, pinned, sort_order, worktree_path, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                model = excluded.model,
                pinned = excluded.pinned,
                sort_order = excluded.sort_order,
                worktree_path = excluded.worktree_path,
                updated_at = excluded.updated_at",
            params![
                session.id,
                session.project_id,
                session.agent.as_str(),
                session.title,
                session.model,
                i64::from(session.pinned),
                session.sort_order,
                wt,
                session.created_at.to_rfc3339(),
                session.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn set_session_pinned(&self, session_id: &str, pinned: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET pinned = ?1 WHERE id = ?2",
            params![i64::from(pinned), session_id],
        )?;
        Ok(())
    }

    /// 批量保存会话的置顶状态与拖拽排序顺序。
    pub fn save_session_order(&self, sessions: &[Session]) -> Result<()> {
        for (idx, s) in sessions.iter().filter(|s| !s.ephemeral).enumerate() {
            self.conn.execute(
                "UPDATE sessions SET pinned = ?1, sort_order = ?2 WHERE id = ?3",
                params![i64::from(s.pinned), idx as i64, s.id],
            )?;
        }
        Ok(())
    }

    pub fn delete_session(&self, session_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        Ok(())
    }

    pub fn get_pref(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM ui_prefs WHERE key = ?1")?;
        let val = stmt.query_row(params![key], |r| r.get(0)).optional()?;
        Ok(val)
    }

    pub fn set_pref(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO ui_prefs (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_crud_pin_and_reload() {
        let dir = std::env::temp_dir().join(format!("onerust-store-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("workbench.db");

        let p1_path = dir.join("alpha");
        let p2_path = dir.join("beta");
        std::fs::create_dir_all(&p1_path).unwrap();
        std::fs::create_dir_all(&p2_path).unwrap();

        let (p1_id, p2_id) = {
            let store = WorkbenchStore::open(&db_path).unwrap();
            let p1 = store.add_project(&p1_path).unwrap();
            let p2 = store.add_project(&p2_path).unwrap();
            // 重复添加返回同记录
            let p1_dup = store.add_project(&p1_path).unwrap();
            assert_eq!(p1.id, p1_dup.id);

            // 置顶 p2，折叠 p1
            store.set_project_pinned(&p2.id, true).unwrap();
            store.set_project_collapsed(&p1.id, true).unwrap();
            store.set_pref("sidebar_width", "290").unwrap();
            (p1.id, p2.id)
        };

        // 模拟应用重启后重新打开 SQLite
        let reopened = WorkbenchStore::open(&db_path).unwrap();
        let projects = reopened.list_projects().unwrap();
        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0].id, p2_id);
        assert!(projects[0].pinned);
        assert_eq!(projects[1].id, p1_id);
        assert!(projects[1].collapsed);
        assert_eq!(
            reopened.get_pref("sidebar_width").unwrap().as_deref(),
            Some("290")
        );

        reopened.remove_project(&p1_id).unwrap();
        assert_eq!(reopened.list_projects().unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_persistence_and_cascade_delete() {
        let store = WorkbenchStore::open_in_memory().unwrap();
        let p = store.add_project("/tmp").unwrap();
        let s = Session {
            id: Uuid::new_v4().to_string(),
            project_id: p.id.clone(),
            agent: AgentKind::ClaudeCode,
            title: "测试会话".to_string(),
            model: Some("claude-opus-4".to_string()),
            status: SessionStatus::Ready,
            pinned: false,
            sort_order: 0,
            worktree_path: None,
            ephemeral: false,
            scratch_dir: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        store.upsert_session(&s).unwrap();
        assert_eq!(store.list_sessions().unwrap().len(), 1);

        store.remove_project(&p.id).unwrap();
        assert_eq!(store.list_sessions().unwrap().len(), 0);
    }

    #[test]
    fn ephemeral_session_is_never_persisted() {
        let store = WorkbenchStore::open_in_memory().unwrap();
        let s = Session {
            id: Uuid::new_v4().to_string(),
            project_id: String::new(),
            agent: AgentKind::ClaudeCode,
            title: "临时会话".to_string(),
            model: None,
            status: SessionStatus::Running,
            pinned: false,
            sort_order: 0,
            worktree_path: None,
            ephemeral: true,
            scratch_dir: Some(PathBuf::from("/tmp/agentone-scratch/test")),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        store.upsert_session(&s).unwrap();
        store.save_session_order(&[s]).unwrap();
        assert!(store.list_sessions().unwrap().is_empty());
    }
}
