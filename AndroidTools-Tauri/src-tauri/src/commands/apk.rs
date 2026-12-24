use crate::context::AppContext;
use crate::domain::{ApkInspect, FileItem};
use crate::error::{AppError, AppResult};
use crate::services::apk::{ApkDiffResult, ApkService, JadxOutcome, PreviewResult, SearchMatch, SignOutcome};
use serde_json::Value;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn apk_import(ctx: State<'_, Arc<AppContext>>, path: String) -> AppResult<ApkInspect> {
    let ctx = ctx.inner().clone();
    ctx.apk.inspect(&path).await
}

#[tauri::command]
pub async fn apk_analyze(ctx: State<'_, Arc<AppContext>>, path: String) -> AppResult<ApkInspect> {
    let ctx = ctx.inner().clone();
    ctx.apk.inspect(&path).await
}

#[tauri::command]
pub async fn apk_jadx(
    ctx: State<'_, Arc<AppContext>>,
    apk: String,
    output_dir: String,
) -> AppResult<JadxOutcome> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    let apk_for_task = apk.clone();
    let output_for_task = output_dir.clone();
    // jadx exit 3 is a *partial success* and must not be logged as a hard task failure.
    ctx.run_task("apk.jadx", &format!("jadx 反编译 {}", apk), None, move |task| async move {
        let result = caller
            .apk
            .jadx_decompile(&apk_for_task, &output_for_task, None)
            .await;
        match &result {
            Ok(outcome) if outcome.status == "partial" => {
                caller.log_task(&task.id, "warning", &outcome.message).await;
            }
            Ok(outcome) => caller.log_task(&task.id, "success", &outcome.message).await,
            Err(err) => caller.log_task(&task.id, "error", &err.message).await,
        }
        result
    })
    .await
}

#[tauri::command]
pub async fn apk_decode(
    ctx: State<'_, Arc<AppContext>>,
    apk: String,
    output_dir: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    let apk_for_task = apk.clone();
    ctx.run_task("apk.decode", &format!("apktool 解码 {}", apk), None, move |_task| async move {
        caller.apk.apktool_decode(&apk_for_task, &output_dir, None).await
    })
    .await
}

#[tauri::command]
pub async fn apk_build(
    ctx: State<'_, Arc<AppContext>>,
    project_dir: String,
    output_apk: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    ctx.run_task("apk.build", &format!("apktool 构建 {}", output_apk), None, move |_task| async move {
        caller.apk.apktool_build(&project_dir, &output_apk, None).await
    })
    .await
}

#[tauri::command]
pub async fn apk_align(
    ctx: State<'_, Arc<AppContext>>,
    input_apk: String,
    output_apk: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    ctx.run_task("apk.align", &format!("zipalign {}", output_apk), None, move |_task| async move {
        caller.apk.align(&input_apk, &output_apk).await
    })
    .await
}

#[tauri::command]
pub async fn apk_sign(
    ctx: State<'_, Arc<AppContext>>,
    input_apk: String,
    keystore: String,
    alias: String,
    keystore_password: String,
    key_password: Option<String>,
    output_apk: String,
) -> AppResult<SignOutcome> {
    let ctx = ctx.inner().clone();
    let caller = ctx.clone();
    ctx.run_task("apk.sign", &format!("APK 签名 {}", input_apk), None, move |task| async move {
        let result = caller
            .apk
            .sign(
                &input_apk,
                &keystore,
                &alias,
                &keystore_password,
                key_password.as_deref(),
                &output_apk,
            )
            .await;
        match &result {
            Ok(out) => caller.log_task(&task.id, "success", &format!("签名并验签通过：{}", out.output_path)).await,
            Err(err) => caller.log_task(&task.id, "error", &format!("{}: {}", err.code, err.message)).await,
        }
        result
    })
    .await
}

#[tauri::command]
pub async fn apk_verify(ctx: State<'_, Arc<AppContext>>, apk: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    ctx.apk.verify(&apk).await
}

#[tauri::command]
pub async fn apk_diff(
    ctx: State<'_, Arc<AppContext>>,
    left: String,
    right: String,
) -> AppResult<ApkDiffResult> {
    let ctx = ctx.inner().clone();
    ctx.apk.diff(&left, &right).await
}

#[tauri::command]
pub async fn apk_search(
    ctx: State<'_, Arc<AppContext>>,
    workspace: String,
    query: String,
    regex: Option<bool>,
) -> AppResult<Vec<SearchMatch>> {
    let ctx = ctx.inner().clone();
    ctx.apk.search(&workspace, &query, regex.unwrap_or(false)).await
}

#[tauri::command]
pub async fn apk_preview(path: String) -> AppResult<PreviewResult> {
    ApkService::preview(&path)
}

#[tauri::command]
pub async fn apk_list_dir(path: String, _depth: Option<u32>) -> AppResult<Vec<FileItem>> {
    let pb = std::path::PathBuf::from(path.trim());
    if !pb.is_dir() {
        return Err(AppError::invalid_input("目录不存在。"));
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&pb)? {
        let entry = entry?;
        let meta = std::fs::symlink_metadata(entry.path())?;
        let is_symlink = meta.file_type().is_symlink();
        items.push(FileItem {
            name: entry.file_name().to_string_lossy().to_string(),
            path: entry.path().to_string_lossy().to_string(),
            is_directory: !is_symlink && meta.is_dir(),
            is_symlink,
            size: if meta.is_dir() { None } else { Some(meta.len()) },
            modified_at: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp(d.as_secs() as i64, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default()
                }),
        });
    }
    items.sort_by(|a, b| b.is_directory.cmp(&a.is_directory).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(items)
}

#[tauri::command]
pub async fn apk_recent(ctx: State<'_, Arc<AppContext>>, limit: Option<i64>) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    Ok(serde_json::json!({ "items": ctx.db.list_recent_projects(limit.unwrap_or(20))? }))
}
