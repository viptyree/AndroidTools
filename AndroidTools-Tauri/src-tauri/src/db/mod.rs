use crate::domain::{NodeRun, TaskEvent, TaskRecord, Workflow, WorkflowRun};
use crate::error::{AppError, AppResult};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;")?;
        let db = Self { conn: Mutex::new(conn) };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn: Mutex::new(conn) };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS settings(
              key TEXT PRIMARY KEY,
              value_json TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS devices(
              serial TEXT PRIMARY KEY,
              model TEXT,
              metadata_json TEXT,
              last_seen TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS recent_projects(
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              kind TEXT NOT NULL,
              path TEXT NOT NULL,
              device_serial TEXT,
              updated_at TEXT NOT NULL,
              metadata_json TEXT
            );
            CREATE TABLE IF NOT EXISTS tasks(
              id TEXT PRIMARY KEY,
              kind TEXT NOT NULL,
              title TEXT NOT NULL,
              state TEXT NOT NULL,
              device_serial TEXT,
              args_redacted TEXT,
              output_path TEXT,
              error_json TEXT,
              created_at TEXT NOT NULL,
              started_at TEXT,
              ended_at TEXT,
              progress REAL,
              result_ref TEXT
            );
            CREATE TABLE IF NOT EXISTS task_events(
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              task_id TEXT NOT NULL,
              seq INTEGER NOT NULL,
              level TEXT NOT NULL,
              message_redacted TEXT NOT NULL,
              occurred_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_task_events_task ON task_events(task_id, seq);
            CREATE TABLE IF NOT EXISTS workflows(
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              schema_version INTEGER NOT NULL,
              revision INTEGER NOT NULL,
              graph_json TEXT NOT NULL,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workflow_versions(
              workflow_id TEXT NOT NULL,
              revision INTEGER NOT NULL,
              graph_json TEXT NOT NULL,
              created_at TEXT NOT NULL,
              PRIMARY KEY(workflow_id, revision)
            );
            CREATE TABLE IF NOT EXISTS workflow_runs(
              id TEXT PRIMARY KEY,
              workflow_id TEXT NOT NULL,
              version INTEGER NOT NULL,
              state TEXT NOT NULL,
              selected_device TEXT,
              inputs_redacted TEXT,
              started_at TEXT,
              ended_at TEXT,
              error TEXT,
              graph_json TEXT
            );
            CREATE TABLE IF NOT EXISTS workflow_node_runs(
              run_id TEXT NOT NULL,
              node_id TEXT NOT NULL,
              attempt INTEGER NOT NULL,
              state TEXT NOT NULL,
              input_json TEXT,
              output_json TEXT,
              error_json TEXT,
              started_at TEXT,
              ended_at TEXT,
              PRIMARY KEY(run_id, node_id, attempt)
            );
            CREATE TABLE IF NOT EXISTS artifacts(
              id TEXT PRIMARY KEY,
              run_id TEXT,
              node_id TEXT,
              kind TEXT,
              path TEXT NOT NULL,
              sha256 TEXT,
              size INTEGER,
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS file_favorites(
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              device_serial TEXT,
              path TEXT NOT NULL,
              side TEXT NOT NULL,
              label TEXT,
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS media_history(
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              device_serial TEXT,
              path TEXT NOT NULL,
              kind TEXT NOT NULL,
              created_at TEXT NOT NULL,
              metadata_json TEXT
            );
            CREATE TABLE IF NOT EXISTS tool_installs(
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              tool_id TEXT NOT NULL,
              version TEXT,
              os TEXT,
              arch TEXT,
              source TEXT,
              sha256 TEXT,
              status TEXT NOT NULL,
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS command_templates(
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              name TEXT NOT NULL,
              argv_template_json TEXT NOT NULL,
              risk_level TEXT NOT NULL,
              created_at TEXT NOT NULL
            );
            "#,
        )?;
        // Seed default command templates once.
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM command_templates", [], |r| r.get(0))?;
        if count == 0 {
            let now = now_iso();
            let defaults: [(&str, Value, &str); 4] = [
                ("列出第三方应用", serde_json::json!(["shell", "pm", "list", "packages", "-3"]), "low"),
                ("读取设备属性", serde_json::json!(["shell", "getprop", "ro.product.model"]), "low"),
                ("查看电池状态", serde_json::json!(["shell", "dumpsys", "battery"]), "low"),
                ("查看屏幕分辨率", serde_json::json!(["shell", "wm", "size"]), "low"),
            ];
            for (name, argv, risk) in defaults {
                conn.execute(
                    "INSERT INTO command_templates(name, argv_template_json, risk_level, created_at) VALUES(?1,?2,?3,?4)",
                    params![name, argv.to_string(), risk, now],
                )?;
            }
        }
        Ok(())
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings(key, value_json, updated_at) VALUES(?1,?2,?3)
             ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at",
            params![key, value.to_string(), now_iso()],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<Value>> {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row("SELECT value_json FROM settings WHERE key=?1", params![key], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn all_settings(&self) -> AppResult<Vec<(String, Value)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT key, value_json FROM settings ORDER BY key")?;
        let rows = stmt.query_map([], |r| {
            let key: String = r.get(0)?;
            let raw: String = r.get(1)?;
            Ok((key, raw))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (key, raw) = row?;
            if let Ok(value) = serde_json::from_str(&raw) {
                out.push((key, value));
            }
        }
        Ok(out)
    }

    pub fn delete_setting(&self, key: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM settings WHERE key=?1", params![key])?;
        Ok(())
    }

    // ---- devices history ----
    pub fn upsert_devices(&self, devices: &[crate::domain::Device]) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        for d in devices {
            let meta = serde_json::json!({
                "state": d.state,
                "product": d.product,
                "transportId": d.transport_id,
                "stateRaw": d.state_raw,
            });
            conn.execute(
                "INSERT INTO devices(serial, model, metadata_json, last_seen) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(serial) DO UPDATE SET model=excluded.model, metadata_json=excluded.metadata_json, last_seen=excluded.last_seen",
                params![d.serial, d.model, meta.to_string(), d.last_seen],
            )?;
        }
        Ok(())
    }

    // ---- tasks ----
    pub fn insert_task(&self, task: &TaskRecord) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tasks(id, kind, title, state, device_serial, error_json, created_at, started_at, ended_at, progress, result_ref)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                task.id,
                task.kind,
                task.title,
                task.status,
                task.device_serial,
                task.error.as_ref().map(|e| serde_json::to_string(e).unwrap_or_default()),
                task.started_at.clone().unwrap_or_else(now_iso),
                task.started_at,
                task.ended_at,
                task.progress,
                task.result_ref
            ],
        )?;
        Ok(())
    }

    pub fn update_task(&self, task: &TaskRecord) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tasks SET state=?2, progress=?3, ended_at=?4, result_ref=?5, error_json=?6 WHERE id=?1",
            params![
                task.id,
                task.status,
                task.progress,
                task.ended_at,
                task.result_ref,
                task.error.as_ref().map(|e| serde_json::to_string(e).unwrap_or_default())
            ],
        )?;
        Ok(())
    }

    pub fn add_task_event(&self, task_id: &str, seq: i64, level: &str, message: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO task_events(task_id, seq, level, message_redacted, occurred_at) VALUES(?1,?2,?3,?4,?5)",
            params![task_id, seq, level, message, now_iso()],
        )?;
        Ok(())
    }

    pub fn next_task_seq(&self, task_id: &str) -> AppResult<i64> {
        let conn = self.conn.lock().unwrap();
        let max: Option<i64> = conn.query_row(
            "SELECT MAX(seq) FROM task_events WHERE task_id=?1",
            params![task_id],
            |r| r.get(0),
        )?;
        Ok(max.unwrap_or(0) + 1)
    }

    pub fn list_tasks(&self, limit: i64) -> AppResult<Vec<TaskRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, title, state, device_serial, progress, started_at, ended_at, result_ref, error_json
             FROM tasks ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 500)], |r| {
            let error_raw: Option<String> = r.get(9)?;
            Ok(TaskRecord {
                id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                status: r.get(3)?,
                device_serial: r.get(4)?,
                progress: r.get(5)?,
                started_at: r.get(6)?,
                ended_at: r.get(7)?,
                result_ref: r.get(8)?,
                error: error_raw.and_then(|s| serde_json::from_str(&s).ok()),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_task(&self, id: &str) -> AppResult<Option<TaskRecord>> {
        Ok(self.list_tasks(500)?.into_iter().find(|t| t.id == id))
    }

    pub fn task_events(&self, task_id: &str) -> AppResult<Vec<TaskEvent>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, task_id, seq, level, message_redacted, occurred_at FROM task_events WHERE task_id=?1 ORDER BY seq",
        )?;
        let rows = stmt.query_map(params![task_id], |r| {
            Ok(TaskEvent {
                id: r.get(0)?,
                task_id: r.get(1)?,
                seq: r.get(2)?,
                level: r.get(3)?,
                message: r.get(4)?,
                occurred_at: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // ---- workflows ----
    pub fn save_workflow(&self, wf: &Workflow) -> AppResult<()> {
        let graph = serde_json::json!({
            "name": wf.name,
            "nodes": wf.nodes,
            "edges": wf.edges,
        });
        let graph_text = graph.to_string();
        let now = now_iso();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let existing: Option<i64> = tx
            .query_row("SELECT revision FROM workflows WHERE id=?1", params![wf.id], |r| r.get(0))
            .optional()?;
        let revision = existing.map(|r| r + 1).unwrap_or(1).max(wf.version);
        tx.execute(
            "INSERT INTO workflows(id, name, schema_version, revision, graph_json, created_at, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?6)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, schema_version=excluded.schema_version, revision=excluded.revision, graph_json=excluded.graph_json, updated_at=excluded.updated_at",
            params![wf.id, wf.name, wf.schema_version, revision, graph_text, now],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO workflow_versions(workflow_id, revision, graph_json, created_at) VALUES(?1,?2,?3,?4)",
            params![wf.id, revision, graph_text, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_workflows(&self) -> AppResult<Vec<Workflow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, schema_version, revision, graph_json, updated_at FROM workflows ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, schema_version, version, graph_json, updated_at) = row?;
            if let Ok(graph) = serde_json::from_str::<Value>(&graph_json) {
                out.push(Workflow {
                    id,
                    schema_version,
                    version,
                    name,
                    nodes: graph.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
                    edges: graph.get("edges").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
                    updated_at,
                });
            }
        }
        Ok(out)
    }

    pub fn get_workflow(&self, id: &str) -> AppResult<Option<Workflow>> {
        Ok(self.list_workflows()?.into_iter().find(|w| w.id == id))
    }

    pub fn delete_workflow(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workflows WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn save_run(&self, run: &WorkflowRun, graph_json: Option<&str>) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workflow_runs(id, workflow_id, version, state, selected_device, inputs_redacted, started_at, ended_at, error, graph_json)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET state=excluded.state, ended_at=excluded.ended_at, error=excluded.error",
            params![
                run.id,
                run.workflow_id,
                run.version,
                run.state,
                run.selected_device,
                run.inputs.as_ref().map(|v| v.to_string()),
                run.started_at,
                run.ended_at,
                run.error,
                graph_json
            ],
        )?;
        Ok(())
    }

    pub fn list_runs(&self, workflow_id: Option<&str>, limit: i64) -> AppResult<Vec<WorkflowRun>> {
        let conn = self.conn.lock().unwrap();
        let mut out = Vec::new();
        let build = |r: &rusqlite::Row| -> rusqlite::Result<WorkflowRun> {
            let inputs_raw: Option<String> = r.get(5)?;
            Ok(WorkflowRun {
                id: r.get(0)?,
                workflow_id: r.get(1)?,
                version: r.get(2)?,
                state: r.get(3)?,
                selected_device: r.get(4)?,
                inputs: inputs_raw.and_then(|s| serde_json::from_str(&s).ok()),
                started_at: r.get(6)?,
                ended_at: r.get(7)?,
                error: r.get(8)?,
            })
        };
        if let Some(wf) = workflow_id {
            let mut stmt = conn.prepare(
                "SELECT id, workflow_id, version, state, selected_device, inputs_redacted, started_at, ended_at, error
                 FROM workflow_runs WHERE workflow_id=?1 ORDER BY started_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![wf, limit.clamp(1, 200)], build)?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, workflow_id, version, state, selected_device, inputs_redacted, started_at, ended_at, error
                 FROM workflow_runs ORDER BY started_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit.clamp(1, 200)], build)?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    pub fn get_run(&self, id: &str) -> AppResult<Option<(WorkflowRun, Option<Value>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, workflow_id, version, state, selected_device, inputs_redacted, started_at, ended_at, error, graph_json
             FROM workflow_runs WHERE id=?1",
        )?;
        let row = stmt
            .query_row(params![id], |r| {
                let inputs_raw: Option<String> = r.get(5)?;
                let graph_raw: Option<String> = r.get(9)?;
                Ok((
                    WorkflowRun {
                        id: r.get(0)?,
                        workflow_id: r.get(1)?,
                        version: r.get(2)?,
                        state: r.get(3)?,
                        selected_device: r.get(4)?,
                        inputs: inputs_raw.and_then(|s| serde_json::from_str(&s).ok()),
                        started_at: r.get(6)?,
                        ended_at: r.get(7)?,
                        error: r.get(8)?,
                    },
                    graph_raw.and_then(|s| serde_json::from_str(&s).ok()),
                ))
            })
            .optional()?;
        Ok(row)
    }

    pub fn upsert_node_run(&self, nr: &NodeRun) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workflow_node_runs(run_id, node_id, attempt, state, input_json, output_json, error_json, started_at, ended_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(run_id, node_id, attempt) DO UPDATE SET state=excluded.state, output_json=excluded.output_json, error_json=excluded.error_json, ended_at=excluded.ended_at",
            params![
                nr.run_id,
                nr.node_id,
                nr.attempt,
                nr.state,
                nr.inputs.as_ref().map(|v| v.to_string()),
                nr.output.as_ref().map(|v| v.to_string()),
                nr.error.as_ref().map(|e| serde_json::to_string(e).unwrap_or_default()),
                nr.started_at,
                nr.ended_at
            ],
        )?;
        Ok(())
    }

    pub fn list_node_runs(&self, run_id: &str) -> AppResult<Vec<NodeRun>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT run_id, node_id, attempt, state, input_json, output_json, error_json, started_at, ended_at
             FROM workflow_node_runs WHERE run_id=?1 ORDER BY started_at, attempt",
        )?;
        let rows = stmt.query_map(params![run_id], |r| {
            let inputs: Option<String> = r.get(4)?;
            let output: Option<String> = r.get(5)?;
            let error: Option<String> = r.get(6)?;
            Ok(NodeRun {
                run_id: r.get(0)?,
                node_id: r.get(1)?,
                attempt: r.get(2)?,
                state: r.get(3)?,
                inputs: inputs.and_then(|s| serde_json::from_str(&s).ok()),
                output: output.and_then(|s| serde_json::from_str(&s).ok()),
                error: error.and_then(|s| serde_json::from_str(&s).ok()),
                started_at: r.get(7)?,
                ended_at: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_artifact(&self, run_id: Option<&str>, node_id: Option<&str>, kind: &str, path: &str, sha: Option<&str>, size: Option<i64>) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO artifacts(id, run_id, node_id, kind, path, sha256, size, created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![uuid::Uuid::new_v4().to_string(), run_id, node_id, kind, path, sha, size, now_iso()],
        )?;
        Ok(())
    }

    pub fn add_recent_project(&self, kind: &str, path: &str, device_serial: Option<&str>) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM recent_projects WHERE kind=?1 AND path=?2",
            params![kind, path],
        )?;
        conn.execute(
            "INSERT INTO recent_projects(kind, path, device_serial, updated_at) VALUES(?1,?2,?3,?4)",
            params![kind, path, device_serial, now_iso()],
        )?;
        Ok(())
    }

    pub fn list_recent_projects(&self, limit: i64) -> AppResult<Vec<Value>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, path, device_serial, updated_at FROM recent_projects ORDER BY updated_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 100)], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "kind": r.get::<_, String>(1)?,
                "path": r.get::<_, String>(2)?,
                "deviceSerial": r.get::<_, Option<String>>(3)?,
                "updatedAt": r.get::<_, String>(4)?,
            }))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_media_history(&self, device_serial: &str, path: &str, kind: &str, meta: &Value) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO media_history(device_serial, path, kind, created_at, metadata_json) VALUES(?1,?2,?3,?4,?5)",
            params![device_serial, path, kind, now_iso(), meta.to_string()],
        )?;
        Ok(())
    }

    pub fn list_media_history(&self, limit: i64) -> AppResult<Vec<Value>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, device_serial, path, kind, created_at, metadata_json FROM media_history ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 200)], |r| {
            let meta: Option<String> = r.get(5)?;
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "deviceSerial": r.get::<_, Option<String>>(1)?,
                "path": r.get::<_, String>(2)?,
                "kind": r.get::<_, String>(3)?,
                "createdAt": r.get::<_, String>(4)?,
                "metadata": meta.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
            }))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_favorite(&self, device_serial: Option<&str>, path: &str, side: &str, label: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO file_favorites(device_serial, path, side, label, created_at) VALUES(?1,?2,?3,?4,?5)",
            params![device_serial, path, side, label, now_iso()],
        )?;
        Ok(())
    }

    pub fn list_favorites(&self) -> AppResult<Vec<Value>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, device_serial, path, side, label FROM file_favorites ORDER BY created_at DESC LIMIT 200",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "deviceSerial": r.get::<_, Option<String>>(1)?,
                "path": r.get::<_, String>(2)?,
                "side": r.get::<_, String>(3)?,
                "label": r.get::<_, Option<String>>(4)?,
            }))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn remove_favorite(&self, id: i64) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM file_favorites WHERE id=?1", params![id])?;
        Ok(())
    }


    pub fn delete_task(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM task_events WHERE task_id=?1", params![id])?;
        conn.execute("DELETE FROM tasks WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn mark_interrupted_runs(&self) -> AppResult<usize> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE workflow_runs SET state='interrupted', ended_at=?1, error='应用上次退出时运行尚未结束' WHERE state IN ('running','queued','paused','cancelling')",
            params![now_iso()],
        )?;
        let _ = conn.execute(
            "UPDATE tasks SET state='interrupted' WHERE kind='workflow' AND state IN ('running','queued')",
            [],
        );
        Ok(changed)
    }

    pub fn record_tool_install(&self, tool_id: &str, version: Option<&str>, source: &str, status: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tool_installs(tool_id, version, os, arch, source, status, created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                tool_id,
                version,
                std::env::consts::OS,
                std::env::consts::ARCH,
                source,
                status,
                now_iso()
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("ui.theme", &serde_json::json!("dark")).unwrap();
        assert_eq!(db.get_setting("ui.theme").unwrap(), Some(serde_json::json!("dark")));
        db.delete_setting("ui.theme").unwrap();
        assert_eq!(db.get_setting("ui.theme").unwrap(), None);
    }

    #[test]
    fn workflow_saves_versions_and_lists() {
        let db = Database::open_in_memory().unwrap();
        let wf = Workflow {
            id: "wf-1".into(),
            schema_version: 1,
            version: 1,
            name: "test".into(),
            nodes: vec![serde_json::json!({"id":"start","type":"start"})],
            edges: vec![],
            updated_at: now_iso(),
        };
        db.save_workflow(&wf).unwrap();
        db.save_workflow(&wf).unwrap();
        let list = db.list_workflows().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].version, 2);
        assert_eq!(list[0].nodes.len(), 1);
    }

    #[test]
    fn tasks_and_events_persist() {
        let db = Database::open_in_memory().unwrap();
        let task = TaskRecord {
            id: "t1".into(),
            kind: "test".into(),
            title: "Test".into(),
            status: "queued".into(),
            ..Default::default()
        };
        db.insert_task(&task).unwrap();
        db.add_task_event("t1", 1, "info", "started").unwrap();
        db.add_task_event("t1", 2, "success", "done").unwrap();
        let events = db.task_events("t1").unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].seq, 2);
        assert_eq!(db.next_task_seq("t1").unwrap(), 3);
    }
}
