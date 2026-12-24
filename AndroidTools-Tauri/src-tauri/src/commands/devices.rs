use crate::commands::resolve_serial;
use crate::context::AppContext;
use crate::domain::{Device, DeviceInfo};
use crate::error::{AppError, AppResult};
use crate::security::validate_serial;
use serde_json::{json, Value};
use std::future::Future;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn adb_list_devices(ctx: State<'_, Arc<AppContext>>) -> AppResult<Vec<Device>> {
    let ctx = ctx.inner().clone();
    let devices = ctx.adb.list_devices().await?;
    ctx.emit_with_seq("device.changed", "devices", json!({ "devices": devices }));
    Ok(devices)
}

#[tauri::command]
pub async fn adb_select_device(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
) -> AppResult<Option<String>> {
    let ctx = ctx.inner().clone();
    match serial.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(s) => {
            let s = validate_serial(s)?;
            ctx.db.set_setting("ui.selectedDevice", &json!(s))?;
            Ok(Some(s))
        }
        None => {
            ctx.db.delete_setting("ui.selectedDevice")?;
            Ok(None)
        }
    }
}

#[tauri::command]
pub async fn adb_pair(
    ctx: State<'_, Arc<AppContext>>,
    address: String,
    code: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let task_ctx = ctx.clone();
    let title = format!("无线配对 {address}");
    ctx.run_task("adb.pair", &title, None, move |task| async move {
        let _ = task;
        let result = task_ctx.adb.pair(&address, &code).await;
        // Never log or persist the one-time code.
        match &result {
            Ok(msg) => task_ctx.log_task(&task.id, "success", msg).await,
            Err(err) => task_ctx.log_task(&task.id, "error", &format!("{}: {}", err.code, err.message)).await,
        }
        result
    })
    .await
}

#[tauri::command]
pub async fn adb_connect(ctx: State<'_, Arc<AppContext>>, address: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let task_ctx = ctx.clone();
    let title = format!("无线连接 {address}");
    let context_for_task = ctx.clone();
    ctx.run_task("adb.connect", &title, None, move |_task| async move {
        let result = context_for_task.adb.connect(&address, None).await?;
        let devices = context_for_task.adb.list_devices().await.unwrap_or_default();
        task_ctx.emit_with_seq("device.changed", "devices", json!({ "devices": devices }));
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn adb_disconnect(ctx: State<'_, Arc<AppContext>>, address: Option<String>) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    ctx.run_task("adb.disconnect", "断开无线设备", None, move |_task| async move {
        let result = caller.adb.disconnect(address.as_deref()).await?;
        let devices = caller.adb.list_devices().await.unwrap_or_default();
        caller.emit_with_seq("device.changed", "devices", json!({ "devices": devices }));
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn adb_server_action(ctx: State<'_, Arc<AppContext>>, action: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    let label = if action == "stop" { "停止 ADB server" } else { "启动 ADB server" };
    ctx.run_task("adb.server", label, None, move |_task| async move {
        caller.adb.server_action(&action).await
    })
    .await
}

#[tauri::command]
pub async fn adb_device_info(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
) -> AppResult<DeviceInfo> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.adb.device_info(&serial).await
}

#[tauri::command]
pub async fn adb_reboot(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    mode: String,
    confirmed: bool,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    if !confirmed {
        return Err(AppError::invalid_input("重启设备需要明确确认。"));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("adb.reboot", &format!("重启设备 {serial} ({mode})"), Some(&serial), move |_task| async move {
        caller.adb.reboot(&s, &mode, true).await
    })
    .await
}

#[tauri::command]
pub async fn adb_root_status(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    try_su: Option<bool>,
) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.adb.root_status(&serial, try_su.unwrap_or(false)).await
}

#[tauri::command]
pub async fn adb_metrics(ctx: State<'_, Arc<AppContext>>, serial: Option<String>) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let battery = ctx.adb.shell_string(&serial, "dumpsys battery", Some(15_000)).await.unwrap_or_default();
    let meminfo = ctx.adb.shell_string(&serial, "cat /proc/meminfo", Some(15_000)).await.unwrap_or_default();
    let loadavg = ctx.adb.shell_string(&serial, "cat /proc/loadavg", Some(15_000)).await.unwrap_or_default();
    let level = battery
        .lines()
        .find_map(|l| l.trim().strip_prefix("level:").map(|v| v.trim().to_string()));
    let mem_total = meminfo
        .lines()
        .find(|l| l.starts_with("MemTotal:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse::<u64>().ok());
    let mem_available = meminfo
        .lines()
        .find(|l| l.starts_with("MemAvailable:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse::<u64>().ok());
    let load = loadavg.split_whitespace().take(3).filter_map(|n| n.parse::<f64>().ok()).collect::<Vec<_>>();
    Ok(json!({
        "timestamp": crate::db::now_iso(),
        "batteryLevel": level.and_then(|s| s.parse::<u32>().ok()),
        "memTotalKb": mem_total,
        "memAvailableKb": mem_available,
        "loadAverage": load,
    }))
}

fn _keep(_: fn() -> Pin<Box<dyn Future<Output = ()> + Send>>) {}

use std::pin::Pin;
