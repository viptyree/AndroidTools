use crate::context::AppContext;
use crate::domain::TaskRecord;
use crate::error::{AppError, AppResult};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn tasks_list(
    ctx: State<'_, Arc<AppContext>>,
    limit: Option<i64>,
    state: Option<String>,
) -> AppResult<Vec<TaskRecord>> {
    let ctx = ctx.inner().clone();
    let tasks = ctx.db.list_tasks(limit.unwrap_or(100))?;
    Ok(match state {
        Some(s) if !s.is_empty() && s != "all" => tasks.into_iter().filter(|t| t.status == s).collect(),
        _ => tasks,
    })
}

#[tauri::command]
pub async fn tasks_get(ctx: State<'_, Arc<AppContext>>, task_id: String) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let task = ctx
        .db
        .get_task(&task_id)?
        .ok_or_else(|| AppError::not_found("任务不存在。"))?;
    let events = ctx.db.task_events(&task_id)?;
    Ok(json!({ "task": task, "events": events }))
}

#[tauri::command]
pub async fn tasks_cancel(ctx: State<'_, Arc<AppContext>>, task_id: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let runs = ctx.runs.lock().await;
    if let Some(control) = runs.get(&task_id) {
        control.cancel.store(true, Ordering::SeqCst);
        control.paused.store(false, Ordering::SeqCst);
        return Ok("已请求取消任务；正在运行的子进程将被终止。".into());
    }
    drop(runs);
    // Also search tasks whose run id equals task_id (workflow task ids are run ids).
    if let Some(task) = ctx.db.get_task(&task_id)? {
        if task.kind.starts_with("workflow") {
            if let Some(control) = ctx.runs.lock().await.get(&task_id) {
                control.cancel.store(true, Ordering::SeqCst);
                return Ok("已请求取消工作流任务。".into());
            }
        }
        return Err(AppError::new(
            "TASK_NOT_CANCELLABLE",
            "该任务不是可取消的长任务，或已经结束。",
        ));
    }
    Err(AppError::not_found("任务不存在。"))
}

#[tauri::command]
pub async fn tasks_retry(ctx: State<'_, Arc<AppContext>>, task_id: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let task = ctx
        .db
        .get_task(&task_id)?
        .ok_or_else(|| AppError::not_found("任务不存在。"))?;
    if task.kind.starts_with("workflow") {
        let run = ctx
            .db
            .get_run(&task_id)?
            .ok_or_else(|| AppError::not_found("对应运行记录不存在，无法重试。"))?;
        let graph = run.1.ok_or_else(|| AppError::not_found("运行未保存图定义，无法重试。"))?;
        let nodes = graph
            .get("nodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let edges = graph
            .get("edges")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let new_id = crate::commands::workflow::start_workflow_run(
            ctx.clone(),
            run.0.workflow_id.clone(),
            run.0.version,
            nodes,
            edges,
            run.0.selected_device.clone(),
            run.0.inputs.clone().unwrap_or(json!({})),
            false,
            std::collections::HashMap::new(),
        )
        .await?;
        return Ok(format!("已创建重试运行：{new_id}"));
    }
    Err(AppError::new(
        "TASK_NOT_RETRYABLE",
        "该任务没有保存可重放参数，请在对应页面重新执行。",
    ))
}

#[tauri::command]
pub async fn tasks_export_log(
    ctx: State<'_, Arc<AppContext>>,
    task_id: String,
    output_path: Option<String>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let task = ctx
        .db
        .get_task(&task_id)?
        .ok_or_else(|| AppError::not_found("任务不存在。"))?;
    let events = ctx.db.task_events(&task_id)?;
    let mut text = format!(
        "AndroidTools 任务日志\n任务 ID: {}\n类型: {}\n标题: {}\n状态: {}\n设备: {}\n\n",
        task.id, task.kind, task.title, task.status, task.device_serial.unwrap_or_default()
    );
    for ev in events {
        text.push_str(&format!("[{}] {} {} {}\n", ev.occurred_at, ev.seq, ev.level, ev.message));
    }
    let path = match output_path {
        Some(p) if !p.trim().is_empty() => std::path::PathBuf::from(p),
        _ => {
            let dir = ctx
                .db
                .get_setting("export.logDir")?
                .and_then(|v| v.as_str().map(|s| s.to_string()));
            let base = dir
                .map(std::path::PathBuf::from)
                .or_else(crate::services::files::home_dir)
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            base.join("AndroidTools").join("logs")
        }
    };
    std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
    let file = if path.extension().is_some() {
        path
    } else {
        path.join(format!("task-{task_id}.log"))
    };
    std::fs::write(&file, text)?;
    Ok(file.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn tasks_clear(ctx: State<'_, Arc<AppContext>>, state: Option<String>) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let tasks = ctx.db.list_tasks(500)?;
    let mut removed = 0usize;
    for t in tasks {
        let matches = match state.as_deref() {
            Some("finished") => matches!(t.status.as_str(), "success" | "failed" | "cancelled" | "partial"),
            Some(s) if !s.is_empty() && s != "all" => t.status == s,
            _ => true,
        };
        if matches && !ctx.runs.lock().await.contains_key(&t.id) {
            ctx.db.delete_task(&t.id)?;
            removed += 1;
        }
    }
    Ok(format!("已清理 {removed} 条任务记录"))
}
