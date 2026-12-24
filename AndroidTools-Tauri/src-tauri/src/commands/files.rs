use crate::commands::resolve_serial;
use crate::context::AppContext;
use crate::domain::{FileItem, FileOpResult};
use crate::error::{AppError, AppResult};
use crate::services::apk::ApkService;
use crate::services::files::FilesService;
use serde_json::Value;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn files_list_local(path: String) -> AppResult<Vec<FileItem>> {
    FilesService::list_local(&path)
}

#[tauri::command]
pub async fn files_list_remote(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    path: String,
) -> AppResult<Vec<FileItem>> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.files.list_remote(&serial, &path).await
}

#[tauri::command]
pub async fn files_push(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    local_paths: Vec<String>,
    remote_dir: String,
    conflict: Option<String>,
) -> AppResult<Vec<FileOpResult>> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let conflict = conflict.unwrap_or_else(|| "overwrite".into());
    let caller = ctx.clone();
    let s = serial.clone();
    let remote = remote_dir.clone();
    ctx.run_task("files.push", &format!("Push {} 个文件到 {}", local_paths.len(), remote_dir), Some(&serial), move |_task| async move {
        caller.files.push(&s, &local_paths, &remote, &conflict, None).await
    })
    .await
}

#[tauri::command]
pub async fn files_pull(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    remote_paths: Vec<String>,
    local_dir: String,
    conflict: Option<String>,
) -> AppResult<Vec<FileOpResult>> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let conflict = conflict.unwrap_or_else(|| "rename".into());
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("files.pull", &format!("Pull {} 个项目到 {}", remote_paths.len(), local_dir), Some(&serial), move |_task| async move {
        caller.files.pull(&s, &remote_paths, &local_dir, &conflict, None).await
    })
    .await
}

#[tauri::command]
pub async fn files_mkdir(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    side: String,
    parent: String,
    name: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    if side == "local" {
        return FilesService::mkdir_local(&parent, &name);
    }
    if side != "remote" {
        return Err(AppError::invalid_input("side 必须是 local 或 remote。"));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.files.mkdir_remote(&serial, &parent, &name).await
}

#[tauri::command]
pub async fn files_rename(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    side: String,
    path: String,
    new_name: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    if side == "local" {
        return FilesService::rename_local(&path, &new_name);
    }
    if side != "remote" {
        return Err(AppError::invalid_input("side 必须是 local 或 remote。"));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.files.rename_remote(&serial, &path, &new_name).await
}

#[tauri::command]
pub async fn files_delete(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    side: String,
    paths: Vec<String>,
    confirmed: bool,
) -> AppResult<Vec<FileOpResult>> {
    let ctx = ctx.inner().clone();
    if !confirmed {
        return Err(AppError::invalid_input("删除文件需要明确确认。"));
    }
    if paths.is_empty() {
        return Err(AppError::invalid_input("请选择要删除的项目。"));
    }
    if side == "local" {
        let mut results = Vec::new();
        for path in paths {
            match FilesService::delete_local(&path, true) {
                Ok(msg) => results.push(FileOpResult { path, ok: true, message: msg, output_path: None }),
                Err(err) => results.push(FileOpResult { path, ok: false, message: err.message, output_path: None }),
            }
        }
        return Ok(results);
    }
    if side != "remote" {
        return Err(AppError::invalid_input("side 必须是 local 或 remote。"));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.files.delete_remote(&serial, &paths, true).await
}

#[tauri::command]
pub async fn files_preview(path: String) -> AppResult<crate::services::apk::PreviewResult> {
    ApkService::preview(&path)
}

#[tauri::command]
pub async fn files_add_favorite(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    path: String,
    side: String,
    label: String,
) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.files.add_favorite(serial.as_deref(), &path, &side, &label)
}

#[tauri::command]
pub async fn files_list_favorites(ctx: State<'_, Arc<AppContext>>) -> AppResult<Vec<Value>> {
    let ctx = ctx.inner().clone();
    ctx.files.list_favorites()
}

#[tauri::command]
pub async fn files_remove_favorite(ctx: State<'_, Arc<AppContext>>, id: i64) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.files.remove_favorite(id)
}

#[tauri::command]
pub async fn files_recent(ctx: State<'_, Arc<AppContext>>, limit: Option<i64>) -> AppResult<Vec<Value>> {
    let ctx = ctx.inner().clone();
    ctx.db.list_recent_projects(limit.unwrap_or(20))
}

#[tauri::command]
pub async fn files_export_text(path: String, content: String) -> AppResult<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("导出路径不能为空。"));
    }
    if content.len() > 16 * 1024 * 1024 {
        return Err(AppError::invalid_input("导出内容超过 16 MiB 上限。"));
    }
    let pb = std::path::PathBuf::from(trimmed);
    if let Some(parent) = pb.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&pb, content)?;
    Ok(pb.to_string_lossy().to_string())
}
