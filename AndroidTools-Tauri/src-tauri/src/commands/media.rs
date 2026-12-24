use crate::commands::resolve_serial;
use crate::context::AppContext;
use crate::domain::FileOpResult;
use crate::error::{AppError, AppResult};
use serde_json::Value;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn media_screenshot(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    dest_dir: String,
) -> AppResult<FileOpResult> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("media.screenshot", &format!("截图 {serial}"), Some(&serial), move |_task| async move {
        caller.media.screenshot(&s, &dest_dir).await
    })
    .await
}

#[tauri::command]
pub async fn media_latest_screenshots(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    remote_dir: String,
    count: u32,
    dest_dir: String,
) -> AppResult<Vec<FileOpResult>> {
    let ctx = ctx.inner().clone();
    if !(1..=50).contains(&count) {
        return Err(AppError::invalid_input("拉取数量必须在 1..=50 之间。"));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("media.latest_screenshots", &format!("拉取最新 {count} 张截图"), Some(&serial), move |_task| async move {
        caller.media.latest_screenshots(&s, &remote_dir, count, &dest_dir).await
    })
    .await
}

#[tauri::command]
pub async fn media_record(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    dest_dir: String,
    duration_sec: u32,
    bitrate: Option<u32>,
) -> AppResult<FileOpResult> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let task = ctx
        .start_task("media.record", &format!("录屏 {duration_sec}s"), Some(&serial))
        .await?;
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    ctx.runs.lock().await.insert(
        task.id.clone(),
        std::sync::Arc::new(crate::context::RunControl {
            cancel: cancel.clone(),
            paused: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            workflow_id: "media.record".into(),
        }),
    );
    ctx.log_task(&task.id, "info", "开始录屏；可在任务面板取消").await;
    let result = ctx
        .media
        .record(&serial, &dest_dir, duration_sec, bitrate.unwrap_or(4_000_000), Some(cancel))
        .await;
    ctx.runs.lock().await.remove(&task.id);
    match &result {
        Ok(item) if item.ok => {
            ctx.log_task(&task.id, "success", &item.message).await;
            ctx.finish_task(task, "success", item.output_path.clone(), None).await?;
        }
        Ok(item) => {
            let err = AppError::new("RECORD_FAILED", item.message.clone());
            ctx.log_task(&task.id, "error", &item.message).await;
            ctx.finish_task(task, "failed", None, Some(err.clone())).await?;
            return Err(err);
        }
        Err(err) if err.code == "CANCELLED" => {
            ctx.log_task(&task.id, "warning", &err.message).await;
            ctx.finish_task(task, "cancelled", None, Some(err.clone())).await?;
            return Err(err.clone());
        }
        Err(err) => {
            ctx.log_task(&task.id, "error", &format!("{}: {}", err.code, err.message)).await;
            ctx.finish_task(task, "failed", None, Some(err.clone())).await?;
            return Err(err.clone());
        }
    }
    result
}

#[tauri::command]
pub async fn media_scrcpy_start(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    args: Option<Vec<String>>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.media.scrcpy_start(&serial, &args.unwrap_or_default()).await
}

#[tauri::command]
pub async fn media_scrcpy_stop(ctx: State<'_, Arc<AppContext>>) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    ctx.media.scrcpy_stop().await
}

#[tauri::command]
pub async fn media_ocr(ctx: State<'_, Arc<AppContext>>, image_path: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    ctx.media.ocr(&image_path).await
}

#[tauri::command]
pub async fn media_history(
    ctx: State<'_, Arc<AppContext>>,
    limit: Option<i64>,
) -> AppResult<Vec<Value>> {
    let ctx = ctx.inner().clone();
    ctx.media.history(limit.unwrap_or(50))
}

#[tauri::command]
pub async fn media_save_png(data_url: String, output_path: String) -> AppResult<String> {
    use base64::Engine;
    let trimmed = data_url.trim();
    let encoded = trimmed
        .split_once(",")
        .map(|(_, b)| b)
        .ok_or_else(|| AppError::invalid_input("图片数据必须是 data URL。"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|e| AppError::invalid_input(format!("图片 Base64 解码失败：{e}")))?;
    if !crate::services::media::is_valid_png(&bytes) {
        return Err(AppError::invalid_input("输出不是有效的 PNG 数据。"));
    }
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(AppError::invalid_input("图片超过 32 MiB 上限。"));
    }
    let path = std::path::PathBuf::from(output_path.trim());
    if output_path.trim().is_empty() {
        return Err(AppError::invalid_input("输出路径不能为空。"));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, bytes)?;
    Ok(path.to_string_lossy().to_string())
}
