use crate::commands::resolve_serial;
use crate::context::AppContext;
use crate::domain::{FileOpResult, PackageInfo};
use crate::error::{AppError, AppResult};
use serde_json::Value;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn apps_list(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    include_system: Option<bool>,
) -> AppResult<Vec<PackageInfo>> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.apps.list_packages(&serial, include_system.unwrap_or(false)).await
}

#[tauri::command]
pub async fn apps_install(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    apk: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("apps.install", &format!("安装 APK {}", apk), Some(&serial), move |_task| async move {
        caller.apps.install(&s, &apk).await
    })
    .await
}

#[tauri::command]
pub async fn apps_install_multiple(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    apks: Vec<String>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("apps.install_multiple", &format!("安装 Split APK（{} 个文件）", apks.len()), Some(&serial), move |_task| async move {
        caller.apps.install_multiple(&s, &apks).await
    })
    .await
}

#[tauri::command]
pub async fn apps_uninstall(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
    confirmed: bool,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    if !confirmed {
        return Err(AppError::invalid_input(format!("卸载 {package} 会移除应用及其数据，需要明确确认。")));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("apps.uninstall", &format!("卸载 {package}"), Some(&serial), move |_task| async move {
        caller.apps.uninstall(&s, &package, true).await
    })
    .await
}

#[tauri::command]
pub async fn apps_extract(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
    output_dir: String,
) -> AppResult<Vec<FileOpResult>> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("apps.extract", &format!("提取 APK {package}"), Some(&serial), move |_task| async move {
        caller.apps.extract(&s, &package, &output_dir).await
    })
    .await
}

#[tauri::command]
pub async fn apps_launch(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.apps.launch(&serial, &package).await
}

#[tauri::command]
pub async fn apps_force_stop(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.apps.force_stop(&serial, &package).await
}

#[tauri::command]
pub async fn apps_clear_data(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
    confirmed: bool,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    if !confirmed {
        return Err(AppError::invalid_input("清除应用数据不可恢复，需要二次确认。"));
    }
    let serial = resolve_serial(&ctx, serial).await?;
    let caller = ctx.clone();
    let s = serial.clone();
    ctx.run_task("apps.clear_data", &format!("清除 {package} 数据"), Some(&serial), move |_task| async move {
        caller.apps.clear_data(&s, &package, true).await
    })
    .await
}

#[tauri::command]
pub async fn apps_package_info(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.apps.package_info(&serial, &package).await
}

#[tauri::command]
pub async fn apps_set_enabled(
    ctx: State<'_, Arc<AppContext>>,
    serial: Option<String>,
    package: String,
    enabled: bool,
    confirmed: bool,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let serial = resolve_serial(&ctx, serial).await?;
    ctx.apps.enable(&serial, &package, enabled, confirmed).await
}
