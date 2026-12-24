use crate::context::AppContext;
use crate::domain::ToolStatus;
use crate::error::{AppError, AppResult};
use crate::services::tools::ToolKind;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn system_get_status(ctx: State<'_, Arc<AppContext>>) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let tools = ctx.tools.detect_all().await;
    let devices = ctx.adb.list_devices().await.unwrap_or_default();
    let recent = ctx.db.list_recent_projects(12).unwrap_or_default();
    let tasks = ctx.db.list_tasks(20).unwrap_or_default();
    let selected = ctx
        .db
        .get_setting("ui.selectedDevice")
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(|s| s.to_string()));
    let server_ok = ctx.tools.resolve(ToolKind::Adb).is_some();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "tools": tools,
        "devices": devices,
        "selectedDevice": selected,
        "recentProjects": recent,
        "tasks": tasks,
        "adbServerReachable": server_ok,
        "generatedAt": crate::db::now_iso(),
    }))
}

#[tauri::command]
pub async fn system_detect_tools(ctx: State<'_, Arc<AppContext>>) -> AppResult<Vec<ToolStatus>> {
    let ctx = ctx.inner().clone();
    let tools = ctx.tools.detect_all().await;
    {
        let mut cache = ctx.tool_cache.lock().await;
        cache.clear();
        for t in &tools {
            cache.insert(t.id.clone(), t.clone());
        }
    }
    ctx.emit_with_seq("tool.changed", "tools", json!({ "tools": tools }));
    Ok(tools)
}

#[tauri::command]
pub async fn system_install_tool(
    ctx: State<'_, Arc<AppContext>>,
    tool_id: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let kind = ToolKind::from_id(&tool_id).ok_or_else(|| AppError::invalid_input("未知工具 ID。"))?;
    let task_ctx = ctx.clone();
    let result = ctx
        .run_task("tool.install", &format!("安装 {}", kind.display_name()), None, move |_task| async move {
            task_ctx.tools.install(kind).await
        })
        .await?;
    ctx.emit_with_seq("tool.changed", "tools", json!({ "installed": tool_id }));
    Ok(result)
}

#[tauri::command]
pub async fn system_set_tool_path(
    ctx: State<'_, Arc<AppContext>>,
    tool_id: String,
    path: Option<String>,
) -> AppResult<ToolStatus> {
    let ctx = ctx.inner().clone();
    let kind = ToolKind::from_id(&tool_id).ok_or_else(|| AppError::invalid_input("未知工具 ID。"))?;
    ctx.tools.set_manual_path(kind, path.as_deref())?;
    let status = ctx.tools.status(kind).await;
    ctx.emit_with_seq("tool.changed", "tools", serde_json::to_value(&status).unwrap_or_default());
    Ok(status)
}
