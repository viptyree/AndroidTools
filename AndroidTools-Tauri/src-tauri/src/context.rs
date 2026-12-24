use crate::db::{now_iso, Database};
use crate::domain::TaskRecord;
use crate::error::{AppError, AppResult};
use crate::runtime::process::Runner;
use crate::services::adb::AdbService;
use crate::services::apk::ApkService;
use crate::services::apps::AppsService;
use crate::services::files::FilesService;
use crate::services::media::MediaService;
use crate::services::terminal::TerminalService;
use crate::services::tools::ToolRegistry;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{oneshot, Mutex};

pub struct RunControl {
    pub cancel: Arc<AtomicBool>,
    pub paused: Arc<AtomicBool>,
    pub workflow_id: String,
}

pub struct AppContext {
    pub db: Arc<Database>,
    pub runner: Arc<dyn Runner>,
    pub tools: Arc<ToolRegistry>,
    pub adb: Arc<AdbService>,
    pub apps: Arc<AppsService>,
    pub apk: Arc<ApkService>,
    pub files: Arc<FilesService>,
    pub media: Arc<MediaService>,
    pub terminal: Arc<TerminalService>,
    pub app: Option<AppHandle>,
    pub runs: Mutex<HashMap<String, Arc<RunControl>>>,
    pub approvals: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    pub tool_cache: Mutex<HashMap<String, crate::domain::ToolStatus>>,
    pub task_seq: Mutex<HashMap<String, i64>>,
}

impl AppContext {
    pub fn new(db: Arc<Database>, runner: Arc<dyn Runner>, app: Option<AppHandle>) -> Arc<Self> {
        let tools = Arc::new(ToolRegistry::new(db.clone(), runner.clone()));
        let adb = Arc::new(AdbService::new(runner.clone(), tools.clone(), db.clone()));
        let apps = Arc::new(AppsService::new(adb.clone(), db.clone()));
        let apk = Arc::new(ApkService::new(runner.clone(), tools.clone(), db.clone()));
        let files = Arc::new(FilesService::new(adb.clone(), db.clone()));
        let media = Arc::new(MediaService::new(adb.clone(), runner.clone(), tools.clone(), db.clone()));
        let terminal = Arc::new(TerminalService::new(adb.clone()));
        Arc::new(Self {
            db,
            runner,
            tools,
            adb,
            apps,
            apk,
            files,
            media,
            terminal,
            app,
            runs: Mutex::new(HashMap::new()),
            approvals: Mutex::new(HashMap::new()),
            tool_cache: Mutex::new(HashMap::new()),
            task_seq: Mutex::new(HashMap::new()),
        })
    }

    pub fn emit(&self, event: &str, payload: serde_json::Value) {
        if let Some(app) = &self.app {
            let _ = app.emit(event, payload);
        }
    }

    pub fn emit_with_seq(&self, event: &str, scope_id: &str, payload: serde_json::Value) {
        self.emit(
            event,
            json!({
                "seq": next_seq(),
                "timestamp": now_iso(),
                "scopeId": scope_id,
                "data": payload,
            }),
        );
    }

    pub async fn start_task(
        &self,
        kind: &str,
        title: &str,
        device_serial: Option<&str>,
    ) -> AppResult<TaskRecord> {
        let task = TaskRecord {
            id: uuid::Uuid::new_v4().to_string(),
            kind: kind.to_string(),
            title: title.to_string(),
            status: "running".to_string(),
            device_serial: device_serial.map(|s| s.to_string()),
            progress: Some(0.0),
            started_at: Some(now_iso()),
            ended_at: None,
            result_ref: None,
            error: None,
        };
        self.db.insert_task(&task)?;
        self.emit_with_seq("task.changed", &task.id, serde_json::to_value(&task).unwrap_or_default());
        Ok(task)
    }

    pub async fn log_task(&self, task_id: &str, level: &str, message: &str) {
        let seq = {
            let mut guard = self.task_seq.lock().await;
            let entry = guard.entry(task_id.to_string()).or_insert_with(|| {
                self.db.next_task_seq(task_id).unwrap_or(1)
            });
            let seq = *entry;
            *entry += 1;
            seq
        };
        let _ = self.db.add_task_event(task_id, seq, level, message);
        self.emit_with_seq(
            "task.output",
            task_id,
            json!({ "taskId": task_id, "seq": seq, "level": level, "message": message }),
        );
    }

    pub async fn finish_task(
        &self,
        mut task: TaskRecord,
        status: &str,
        result_ref: Option<String>,
        error: Option<AppError>,
    ) -> AppResult<()> {
        task.status = status.to_string();
        task.ended_at = Some(now_iso());
        task.progress = Some(1.0);
        task.result_ref = result_ref;
        task.error = error;
        self.db.update_task(&task)?;
        self.emit_with_seq("task.changed", &task.id, serde_json::to_value(&task).unwrap_or_default());
        Ok(())
    }

    /// Run an operation within a recorded task, logging start/end and failures.
    pub async fn run_task<T, F, Fut>(
        &self,
        kind: &str,
        title: &str,
        device_serial: Option<&str>,
        op: F,
    ) -> AppResult<T>
    where
        T: serde::Serialize,
        F: FnOnce(TaskRecord) -> Fut,
        Fut: std::future::Future<Output = AppResult<T>>,
    {
        let task = self.start_task(kind, title, device_serial).await?;
        self.log_task(&task.id, "info", &format!("开始：{title}")).await;
        match op(task.clone()).await {
            Ok(value) => {
                let result_ref = serde_json::to_value(&value)
                    .ok()
                    .and_then(|v| v.get("outputPath").or_else(|| v.get("output_path")).or_else(|| v.get("message")).and_then(|x| x.as_str().map(|s| s.to_string())))
                    .or_else(|| serde_json::to_string(&value).ok());
                self.log_task(&task.id, "success", "操作完成").await;
                self.finish_task(task, "success", result_ref, None).await?;
                Ok(value)
            }
            Err(err) => {
                self.log_task(&task.id, "error", &format!("{}: {}", err.code, err.message)).await;
                let _ = self.finish_task(task, "failed", None, Some(err.clone())).await;
                Err(err)
            }
        }
    }
}

static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn next_seq() -> u64 {
    SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}
