use crate::context::AppContext;
use crate::error::{AppError, AppResult};
use crate::runtime::process::RunOptions;
use crate::services::tools::ToolKind;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use tauri::State;

fn forbidden_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    ["password", "secret", "token", "pairingcode", "paircode", "privatekey", "credential"]
        .iter()
        .any(|word| lower.contains(word))
}

#[tauri::command]
pub async fn settings_get(ctx: State<'_, Arc<AppContext>>) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let mut map = Map::new();
    for (k, v) in ctx.db.all_settings()? {
        map.insert(k, v);
    }
    Ok(Value::Object(map))
}

#[tauri::command]
pub async fn settings_update(
    ctx: State<'_, Arc<AppContext>>,
    patch: Value,
) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let obj = patch
        .as_object()
        .ok_or_else(|| AppError::invalid_input("设置更新必须是 JSON 对象。"))?;
    let allowed_prefixes = ["ui.", "export.", "workflow.", "files.", "media.", "terminal.", "adb.", "ai."];
    for (key, value) in obj {
        if forbidden_key(key) {
            return Err(AppError::invalid_input(format!("设置键 {key} 疑似敏感凭据，禁止持久化。")));
        }
        if !allowed_prefixes.iter().any(|p| key.starts_with(p)) {
            return Err(AppError::invalid_input(format!("不允许写入的设置键：{key}")));
        }
        if key == "ui.selectedDevice" {
            if let Some(s) = value.as_str() {
                let s = crate::security::validate_serial(s)?;
                ctx.db.set_setting(key, &json!(s))?;
                continue;
            }
            if value.is_null() {
                ctx.db.delete_setting(key)?;
                continue;
            }
            return Err(AppError::invalid_input("ui.selectedDevice 必须是序列号字符串或 null。"));
        }
        if key == "adb.pairAddress" {
            if let Some(s) = value.as_str().filter(|s| !s.trim().is_empty()) {
                let s = crate::security::validate_address(s, "配对地址")?;
                ctx.db.set_setting(key, &json!(s))?;
                continue;
            }
            if value.is_null() || value.as_str() == Some("") {
                ctx.db.delete_setting(key)?;
                continue;
            }
        }
        if key == "adb.connectAddress" {
            if let Some(s) = value.as_str().filter(|s| !s.trim().is_empty()) {
                let s = crate::security::validate_address(s, "连接地址")?;
                ctx.db.set_setting(key, &json!(s))?;
                continue;
            }
            if value.is_null() || value.as_str() == Some("") {
                ctx.db.delete_setting(key)?;
                continue;
            }
        }
        let text = value.to_string();
        if text.len() > 256 * 1024 {
            return Err(AppError::invalid_input("单个设置值过大。"));
        }
        ctx.db.set_setting(key, value)?;
    }
    ctx.emit_with_seq("settings.changed", "settings", json!({ "updated": obj.keys().collect::<Vec<_>>() }));
    let mut map = Map::new();
    for (k, v) in ctx.db.all_settings()? {
        map.insert(k, v);
    }
    Ok(Value::Object(map))
}

#[tauri::command]
pub async fn settings_export(ctx: State<'_, Arc<AppContext>>) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let mut map = Map::new();
    for (k, v) in ctx.db.all_settings()? {
        if forbidden_key(&k) {
            continue;
        }
        map.insert(k, v);
    }
    Ok(serde_json::to_string_pretty(&json!({
        "format": "androidtools-settings",
        "version": 1,
        "exportedAt": crate::db::now_iso(),
        "settings": map,
    }))?)
}

#[tauri::command]
pub async fn settings_diagnostics(ctx: State<'_, Arc<AppContext>>) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let tools = ctx.tools.detect_all().await;
    let devices = ctx.adb.list_devices().await.unwrap_or_default();
    let diag = json!({
        "generatedAt": crate::db::now_iso(),
        "appVersion": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "environment": ctx.tools.environment_diagnostics(),
        "tools": tools,
        "devices": devices,
        "adbServer": {
            "available": ctx.tools.resolve(ToolKind::Adb).is_some(),
            "state": if ctx.tools.resolve(ToolKind::Adb).is_some() { "adb 可执行文件已找到" } else { "adb 未找到" },
        },
        "notes": [
            "诊断信息不包含配对码、密码或任何凭据。",
            "Linux 需要 udev 规则与当前用户权限；Windows 可能需要 OEM USB 驱动。",
            "若无线 ADB 不可用，请确认手机与电脑同一局域网且已开启无线调试。"
        ],
    });
    Ok(diag)
}

#[tauri::command]
pub async fn settings_import_legacy(
    ctx: State<'_, Arc<AppContext>>,
    dry_run: Option<bool>,
) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    if std::env::consts::OS != "macos" {
        return Err(AppError::new(
            "LEGACY_IMPORT_UNAVAILABLE",
            "旧版本设置导入仅适用于 macOS（原应用 UserDefaults 域 com.androidtools.mac）。",
        )
        .hint("请根据界面手工填写工具路径与默认目录"));
    }
    let defaults = std::path::PathBuf::from("/usr/bin/defaults");
    let mappings: [(&str, &str, &str); 17] = [
        ("com.androidtools.mac", "AndroidTools.selectedTab", "ui.activeTab"),
        ("com.androidtools.mac", "AndroidTools.selectedDeviceSerial", "ui.selectedDevice"),
        ("com.androidtools.mac", "AndroidTools.adb.pairAddress", "adb.pairAddress"),
        ("com.androidtools.mac", "AndroidTools.adb.connectAddress", "adb.connectAddress"),
        ("com.androidtools.mac", "AndroidTools.apk.inputPath", "apk.inputPath"),
        ("com.androidtools.mac", "AndroidTools.apk.decompileOutputPath", "apk.decompileOutputPath"),
        ("com.androidtools.mac", "AndroidTools.apk.projectPath", "apk.projectPath"),
        ("com.androidtools.mac", "AndroidTools.apk.rebuiltOutputPath", "apk.rebuiltOutputPath"),
        ("com.androidtools.mac", "AndroidTools.transfer.remoteDestination", "files.remoteDestination"),
        ("com.androidtools.mac", "AndroidTools.transfer.browsePath", "files.browsePath"),
        ("com.androidtools.mac", "AndroidTools.transfer.localFiles", "files.localFiles"),
        ("com.androidtools.mac", "AndroidTools.transfer.lastLocalDirectory", "files.lastLocalDirectory"),
        ("com.androidtools.mac", "AndroidTools.transfer.pullDestination", "files.pullDestination"),
        ("com.androidtools.mac", "AndroidTools.screenshots.destination", "media.screenshotsDestination"),
        ("com.androidtools.mac", "AndroidTools.screenshots.remoteDirectory", "media.screenshotsRemoteDirectory"),
        ("com.androidtools.mac", "AndroidTools.screenshots.latestCount", "media.screenshotsLatestCount"),
        ("com.androidtools.mac", "AndroidTools.toolPath.adb", "tool.path.adb"),
    ];
    let mut imported = Map::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut backup = Map::new();
    for (domain, old_key, new_key) in mappings {
        let out = ctx
            .runner
            .run(
                &defaults,
                &["read".into(), domain.into(), old_key.into()],
                RunOptions::new().timeout_ms(8000).output_limit(64 * 1024),
            )
            .await?;
        if out.status != 0 {
            continue;
        }
        let raw = out.stdout.trim().trim_matches('"').to_string();
        if raw.is_empty() {
            continue;
        }
        let value = if let Ok(n) = raw.parse::<i64>() {
            json!(n)
        } else if raw.starts_with('[') || raw.starts_with('{') {
            serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!(raw))
        } else {
            json!(raw.clone())
        };
        let validate_result: AppResult<Value> = match new_key {
            "ui.selectedDevice" => crate::security::validate_serial(&raw).map(|s| json!(s)),
            "adb.pairAddress" => crate::security::validate_address(&raw, "配对地址").map(|s| json!(s)),
            "adb.connectAddress" => crate::security::validate_address(&raw, "连接地址").map(|s| json!(s)),
            "tool.path.adb" => {
                let pb = std::path::PathBuf::from(raw.trim());
                if pb.is_file() {
                    Ok(json!(pb.to_string_lossy()))
                } else {
                    Err(AppError::invalid_input("旧 adb 路径已不存在"))
                }
            }
            "ui.activeTab" => {
                let normalized = raw.to_lowercase();
                let allowed = ["dashboard", "devices", "apps", "apk", "files", "media", "terminal", "tasks", "settings", "adb", "screenshots"];
                if allowed.contains(&normalized.as_str()) {
                    Ok(json!(normalized))
                } else {
                    Err(AppError::invalid_input("未知旧标签值"))
                }
            }
            _ => Ok(value.clone()),
        };
        match validate_result {
            Ok(validated) => {
                if let Some(existing) = ctx.db.get_setting(new_key)? {
                    backup.insert(new_key.to_string(), existing);
                }
                if dry_run != Some(true) {
                    ctx.db.set_setting(new_key, &validated)?;
                }
                imported.insert(new_key.to_string(), validated);
            }
            Err(err) => skipped.push(format!("{old_key}: {}", err.message)),
        }
    }
    // Other legacy tool paths (jadx / apktool) follow the same key pattern.
    if dry_run != Some(true) && !backup.is_empty() {
        ctx.db.set_setting("legacy.migration.backup", &Value::Object(backup.clone()))?;
    }
    if imported.is_empty() && skipped.is_empty() {
        return Err(AppError::new(
            "LEGACY_NOT_FOUND",
            "未在本机读取到旧版 AndroidTools 设置（com.androidtools.mac）。",
        )
        .hint("可在 macOS 终端执行 defaults read com.androidtools.mac 检查，或手工填写设置"));
    }
    Ok(json!({
        "dryRun": dry_run.unwrap_or(false),
        "imported": imported,
        "skipped": skipped,
        "backupKey": if backup.is_empty() { Value::Null } else { json!("legacy.migration.backup") },
        "note": "配对码不会被迁移；工具路径已重新校验存在性。",
    }))
}

#[tauri::command]
pub async fn settings_ai_invoke(
    ctx: State<'_, Arc<AppContext>>,
    endpoint: String,
    model: String,
    prompt: String,
) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let base = endpoint.trim().trim_end_matches('/');
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err(AppError::invalid_input("AI 适配器 endpoint 必须以 http:// 或 https:// 开头。"));
    }
    if base.len() > 512 || base.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::invalid_input("AI 适配器 endpoint 无效。"));
    }
    if model.trim().is_empty() || prompt.trim().is_empty() {
        return Err(AppError::invalid_input("请填写模型名与提示词。"));
    }
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    };
    let payload = json!({
        "model": model.trim(),
        "messages": [{ "role": "user", "content": prompt }],
        "stream": false,
    });
    let curl = if std::path::Path::new("/usr/bin/curl").is_file() {
        std::path::PathBuf::from("/usr/bin/curl")
    } else {
        std::path::PathBuf::from("curl")
    };
    let out = ctx
        .runner
        .run(
            &curl,
            &[
                "-sS".into(),
                "--max-time".into(),
                "60".into(),
                "-X".into(),
                "POST".into(),
                url.clone(),
                "-H".into(),
                "Content-Type: application/json".into(),
                "--data-binary".into(),
                "@-".into(),
            ],
            RunOptions::new().timeout_ms(65_000).stdin(payload.to_string()).output_limit(2 * 1024 * 1024),
        )
        .await?;
    if out.status != 0 {
        return Err(AppError::new("AI_ADAPTER_FAILED", "调用本地 AI 适配器失败").details(out.combined).retryable());
    }
    let parsed: Value = serde_json::from_str(&out.stdout).map_err(|e| {
        AppError::new("AI_ADAPTER_BAD_RESPONSE", format!("AI 适配器返回的不是有效 JSON：{e}")).details(out.stdout.clone())
    })?;
    let content = parsed
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .or_else(|| parsed.get("response").and_then(|v| v.as_str()))
        .or_else(|| parsed.get("message").and_then(|v| v.get("content")).and_then(|v| v.as_str()));
    match content {
        Some(text) => Ok(json!({ "content": text, "endpoint": url, "model": model, "raw": parsed })),
        None => Err(AppError::new(
            "AI_ADAPTER_UNEXPECTED",
            "AI 适配器响应中没有 choices[0].message.content 或 response 字段。",
        )
        .details(parsed.to_string())),
    }
}
