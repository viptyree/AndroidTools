use crate::db::Database;
use crate::domain::{FileOpResult, PackageInfo};
use crate::error::{AppError, AppResult};
use crate::security::{normalize_remote_path, shell_quote, validate_package, validate_serial};
use crate::services::adb::AdbService;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

pub struct AppsService {
    adb: Arc<AdbService>,
    db: Arc<Database>,
}

impl AppsService {
    pub fn new(adb: Arc<AdbService>, db: Arc<Database>) -> Self {
        Self { adb, db }
    }

    pub async fn list_packages(&self, serial: &str, include_system: bool) -> AppResult<Vec<PackageInfo>> {
        let serial = validate_serial(serial)?;
        let flag = if include_system { "-s" } else { "-3" };
        let command = format!("pm list packages {flag} -f");
        let output = match self.adb.shell_string(&serial, &command, Some(60_000)).await {
            Ok(out) if !out.trim().is_empty() => out,
            _ => {
                let fallback = format!("pm list packages {flag}");
                self.adb.shell_string(&serial, &fallback, Some(60_000)).await?
            }
        };
        Ok(parse_package_list(&output, include_system))
    }

    pub async fn install(&self, serial: &str, apk: &str) -> AppResult<String> {
        let result = self.adb.install(serial, apk).await?;
        let _ = self.db.add_recent_project("apk-install", apk, Some(serial));
        Ok(result)
    }

    pub async fn install_multiple(&self, serial: &str, apks: &[String]) -> AppResult<String> {
        self.adb.install_multiple(serial, apks).await
    }

    pub async fn uninstall(&self, serial: &str, package: &str, confirmed: bool) -> AppResult<String> {
        let package = validate_package(package)?;
        if !confirmed {
            return Err(AppError::invalid_input(format!(
                "卸载 {package} 会移除应用及其数据，需要明确确认。"
            )));
        }
        let command = format!("pm uninstall {}", shell_quote(&package));
        let out = self.adb.shell_string(serial, &command, Some(120_000)).await?;
        if !out.contains("Success") {
            return Err(AppError::new("UNINSTALL_FAILED", format!("卸载 {package} 未报告成功")).details(out));
        }
        Ok(format!("已卸载 {package}"))
    }

    pub async fn clear_data(&self, serial: &str, package: &str, confirmed: bool) -> AppResult<String> {
        let package = validate_package(package)?;
        if !confirmed {
            return Err(AppError::invalid_input(format!(
                "清除 {package} 数据不可恢复，需要二次确认。"
            )));
        }
        let command = format!("pm clear {}", shell_quote(&package));
        let out = self.adb.shell_string(serial, &command, Some(60_000)).await?;
        if !out.contains("Success") {
            return Err(AppError::new("CLEAR_FAILED", format!("清除 {package} 数据失败")).details(out));
        }
        Ok(format!("已清除 {package} 数据"))
    }

    pub async fn launch(&self, serial: &str, package: &str) -> AppResult<String> {
        let package = validate_package(package)?;
        let command = format!("monkey -p {} -c android.intent.category.LAUNCHER 1", shell_quote(&package));
        let out = self.adb.shell_string(serial, &command, Some(30_000)).await?;
        if out.contains("No activities found") || out.contains("monkey aborted") {
            return Err(AppError::new("LAUNCH_FAILED", format!("{package} 没有可启动的 Launcher Activity")).details(out));
        }
        Ok(format!("已尝试启动 {package}"))
    }

    pub async fn force_stop(&self, serial: &str, package: &str) -> AppResult<String> {
        let package = validate_package(package)?;
        let command = format!("am force-stop {}", shell_quote(&package));
        let _ = self.adb.shell_string(serial, &command, Some(30_000)).await?;
        Ok(format!("已强制停止 {package}"))
    }

    pub async fn enable(&self, serial: &str, package: &str, enabled: bool, confirmed: bool) -> AppResult<String> {
        let package = validate_package(package)?;
        if !enabled && !confirmed {
            return Err(AppError::invalid_input(format!(
                "停用 {package} 可能影响系统或其他应用，需要明确确认。"
            )));
        }
        let command = if enabled {
            format!("pm enable {}", shell_quote(&package))
        } else {
            format!("pm disable-user --user 0 {}", shell_quote(&package))
        };
        let out = self.adb.shell_string(serial, &command, Some(30_000)).await?;
        if out.contains("Error") || out.contains("Exception") {
            return Err(AppError::new("PACKAGE_OP_FAILED", format!("修改 {package} 状态失败")).details(out));
        }
        Ok(format!("{} {package}", if enabled { "已启用" } else { "已停用" }))
    }

    pub async fn extract(&self, serial: &str, package: &str, output_dir: &str) -> AppResult<Vec<FileOpResult>> {
        let package = validate_package(package)?;
        let dir = PathBuf::from(output_dir);
        std::fs::create_dir_all(&dir)?;
        let command = format!("pm path {}", shell_quote(&package));
        let out = self.adb.shell_string(serial, &command, Some(30_000)).await?;
        let paths: Vec<String> = out
            .lines()
            .filter_map(|line| line.trim().strip_prefix("package:").map(|s| s.to_string()))
            .filter(|p| !p.is_empty())
            .collect();
        if paths.is_empty() {
            return Err(AppError::new("EXTRACT_FAILED", format!("无法获取 {package} 的 APK 路径")).details(out));
        }
        let mut results = Vec::new();
        let mut manifest_entries = Vec::new();
        for remote in &paths {
            let remote_norm = normalize_remote_path(remote, "/")?;
            let name = remote_norm
                .rsplit('/')
                .next()
                .unwrap_or("base.apk")
                .to_string();
            let dest = dir.to_string_lossy().to_string();
            let mut r = self.adb.pull(serial, &[remote_norm.clone()], &dest, "overwrite", None).await?;
            
            manifest_entries.push(serde_json::json!({
                "package": package,
                "remotePath": remote_norm,
                "file": name,
                "ok": r.first().map(|x| x.ok).unwrap_or(false),
            }));
            results.append(&mut r);
        }
        let manifest_path = dir.join(format!("{package}.manifest.json"));
        std::fs::write(
            &manifest_path,
            serde_json::to_string_pretty(&serde_json::json!({
                "package": package,
                "extractedAt": crate::db::now_iso(),
                "files": manifest_entries,
            }))?,
        )?;
        results.push(FileOpResult {
            path: package.to_string(),
            ok: true,
            message: "已写入 manifest.json".into(),
            output_path: Some(manifest_path.to_string_lossy().to_string()),
        });
        Ok(results)
    }

    pub async fn package_info(&self, serial: &str, package: &str) -> AppResult<Value> {
        let package = validate_package(package)?;
        let command = format!("dumpsys package {}", shell_quote(&package));
        let out = self.adb.shell_string(serial, &command, Some(45_000)).await?;
        let parsed = parse_package_dumpsys(&out, &package);
        Ok(parsed)
    }
}

pub fn parse_package_list(output: &str, include_system: bool) -> Vec<PackageInfo> {
    let mut seen: BTreeMap<String, PackageInfo> = BTreeMap::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() || !line.starts_with("package:") {
            continue;
        }
        let rest = &line["package:".len()..];
        let (apk_path, package) = match rest.split_once('=') {
            Some((path, pkg)) => (Some(path.to_string()), pkg.trim().to_string()),
            None => (None, rest.trim().to_string()),
        };
        if package.is_empty() || package.contains(char::is_whitespace) {
            continue;
        }
        let is_system = apk_path
            .as_ref()
            .map(|p| p.starts_with("/system") || p.starts_with("/product") || p.starts_with("/vendor") || p.starts_with("/apex"))
            .unwrap_or(!include_system);
        seen.entry(package.clone()).or_insert(PackageInfo {
            package_name: package,
            version_name: None,
            version_code: None,
            label: None,
            is_system,
            apk_path,
        });
    }
    seen.into_values().collect()
}

fn first_value_after<'a>(text: &'a str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let value = rest.trim_start_matches(['=', ':']).trim();
            let value = value.split_whitespace().next().unwrap_or("");
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub fn parse_package_dumpsys(text: &str, package: &str) -> Value {
    let version_name = first_value_after(text, "versionName=");
    let version_code = first_value_after(text, "versionCode=");
    let min_sdk = first_value_after(text, "minSdk=");
    let target_sdk = first_value_after(text, "targetSdk=");
    let first_install = first_value_after(text, "firstInstallTime=");
    let last_update = first_value_after(text, "lastUpdateTime=");
    let code_path = first_value_after(text, "codePath=");
    let mut requested_permissions = Vec::new();
    let mut granted_permissions = Vec::new();
    let mut in_requested = false;
    let mut in_granted = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("requested permissions:") {
            in_requested = true;
            in_granted = false;
            continue;
        }
        if trimmed.starts_with("install permissions:") || trimmed.starts_with("runtime permissions:") {
            in_requested = false;
            in_granted = true;
            continue;
        }
        if trimmed.starts_with("grantedPermissions:") {
            in_granted = true;
            in_requested = false;
            continue;
        }
        if trimmed.ends_with(':') && !trimmed.contains('.') {
            in_requested = false;
            in_granted = false;
            continue;
        }
        if in_requested && trimmed.starts_with("android.permission.") {
            requested_permissions.push(trimmed.to_string());
        }
        if in_granted && trimmed.starts_with("android.permission.") {
            if let Some(p) = trimmed.split(':').next() {
                granted_permissions.push(p.trim().to_string());
            }
        }
    }
    requested_permissions.sort();
    requested_permissions.dedup();
    granted_permissions.sort();
    granted_permissions.dedup();
    serde_json::json!({
        "package": package,
        "versionName": version_name,
        "versionCode": version_code,
        "minSdk": min_sdk,
        "targetSdk": target_sdk,
        "firstInstallTime": first_install,
        "lastUpdateTime": last_update,
        "codePath": code_path,
        "requestedPermissions": requested_permissions,
        "grantedPermissions": granted_permissions,
        "rawLength": text.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_package_list_with_paths() {
        let out = "package:/data/app/~~abc/com.foo-1/base.apk=com.foo\npackage:/system/app/Bar/Bar.apk=com.bar\npackage:com.example.weird\n";
        let list = parse_package_list(out, true);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].package_name, "com.bar");
        assert!(list[0].is_system);
        let foo = list.iter().find(|p| p.package_name == "com.foo").unwrap();
        assert!(!foo.is_system);
        assert!(foo.apk_path.as_deref().unwrap().contains("base.apk"));
    }

    #[test]
    fn parses_dumpsys_metadata() {
        let raw = "Package [com.demo] (abc):\n  versionCode=42 minSdk=24 targetSdk=34\n  versionName=1.2.3\n  codePath=/data/app/com.demo/base.apk\n  firstInstallTime=2026-01-01 00:00:00\n  lastUpdateTime=2026-02-01 00:00:00\n  requested permissions:\n    android.permission.INTERNET\n    android.permission.CAMERA\n  runtime permissions:\n    android.permission.CAMERA: granted=true\n";
        let info = parse_package_dumpsys(raw, "com.demo");
        assert_eq!(info["versionName"], "1.2.3");
        assert_eq!(info["versionCode"], "42");
        assert_eq!(info["requestedPermissions"].as_array().unwrap().len(), 2);
        assert_eq!(info["grantedPermissions"].as_array().unwrap().len(), 1);
    }
}
