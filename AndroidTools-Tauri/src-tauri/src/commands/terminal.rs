use crate::commands::resolve_serial;
use crate::context::AppContext;
use crate::error::{AppError, AppResult};
use crate::security::shell_quote;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn terminal_open(
    app: AppHandle,
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    rows: Option<u16>,
    cols: Option<u16>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.terminal.open_adb_shell(app, &serial, rows.unwrap_or(30), cols.unwrap_or(100)).await
}

#[tauri::command]
pub async fn terminal_send_input(
    ctx: State<'_, Arc<AppContext>>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.terminal.send_input(&session_id, &data).await
}

#[tauri::command]
pub async fn terminal_resize(
    ctx: State<'_, Arc<AppContext>>,
    session_id: String,
    rows: u16,
    cols: u16,
) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.terminal.resize(&session_id, rows, cols).await
}

#[tauri::command]
pub async fn terminal_close(ctx: State<'_, Arc<AppContext>>, session_id: String) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.terminal.close(&session_id).await
}

#[tauri::command]
pub async fn terminal_logcat_start(
    app: AppHandle,
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.terminal.logcat_start(app, &serial).await
}

#[tauri::command]
pub async fn terminal_logcat_stop(
    ctx: State<'_, Arc<AppContext>>,
    session_id: String,
) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.terminal.logcat_stop(&session_id).await
}

#[tauri::command]
pub async fn terminal_run_preset(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    preset_id: String,
    arg: Option<String>,
) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let command = match preset_id.as_str() {
        "device_props" => {
            let prop = arg.unwrap_or_else(|| "ro.product.model".into());
            if !prop.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
                return Err(AppError::invalid_input("属性名包含非法字符。"));
            }
            format!("getprop {}", shell_quote(&prop))
        }
        "third_party_packages" => "pm list packages -3".to_string(),
        "battery_status" => "dumpsys battery".to_string(),
        "screen_size" => "wm size".to_string(),
        _ => return Err(AppError::invalid_input("不支持的一次性命令预设。")),
    };
    let out = ctx.adb.shell_string(&serial, &command, Some(60_000)).await?;
    Ok(json!({ "presetId": preset_id, "command": command, "output": out }))
}
