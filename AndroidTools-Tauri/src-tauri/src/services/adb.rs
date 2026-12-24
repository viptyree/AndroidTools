use crate::db::Database;
use crate::domain::{parse_adb_devices, parse_remote_entries, Device, DeviceInfo, FileItem, FileOpResult};
use crate::error::{AppError, AppResult};
use crate::runtime::process::{CancelFlag, ProcessOutput, RunOptions, Runner};
use crate::security::{
    join_remote, normalize_remote_path, redact, shell_quote, unique_child_path, validate_address,
    validate_pairing_code, validate_serial,
};
use crate::services::tools::{ToolKind, ToolRegistry};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct AdbService {
    runner: Arc<dyn Runner>,
    registry: Arc<ToolRegistry>,
    db: Arc<Database>,
}

impl AdbService {
    pub fn new(runner: Arc<dyn Runner>, registry: Arc<ToolRegistry>, db: Arc<Database>) -> Self {
        Self { runner, registry, db }
    }

    pub fn adb_path(&self) -> AppResult<PathBuf> {
        self.registry.require(ToolKind::Adb)
    }

    pub async fn run_adb_allow_fail(&self, args: &[String], timeout_ms: Option<u64>) -> AppResult<ProcessOutput> {
        let adb = self.adb_path()?;
        let mut opts = RunOptions::new().timeout_ms(timeout_ms.unwrap_or(120_000));
        if let Some(t) = timeout_ms {
            opts.timeout_ms = Some(t);
        }
        let out = self.runner.run(&adb, args, opts).await?;
        if out.timed_out {
            return Err(AppError::new("TIMEOUT", "adb 命令超时").details(out.combined).retryable());
        }
        if out.cancelled {
            return Err(AppError::cancelled());
        }
        Ok(out)
    }

    pub async fn run_adb(&self, args: &[String], timeout_ms: Option<u64>) -> AppResult<ProcessOutput> {
        let out = self.run_adb_allow_fail(args, timeout_ms).await?;
        if out.status != 0 {
            return Err(AppError::command_failed("adb", out.status, &out.combined));
        }
        Ok(out)
    }

    pub async fn run_serial(&self, serial: &str, args: &[String], timeout_ms: Option<u64>) -> AppResult<ProcessOutput> {
        let serial = validate_serial(serial)?;
        let mut full = vec!["-s".to_string(), serial];
        full.extend(args.iter().cloned());
        self.run_adb(&full, timeout_ms).await
    }

    pub async fn run_serial_with_cancel(
        &self,
        serial: &str,
        args: &[String],
        timeout_ms: u64,
        cancel: CancelFlag,
    ) -> AppResult<ProcessOutput> {
        let serial = validate_serial(serial)?;
        let adb = self.adb_path()?;
        let mut full = vec!["-s".to_string(), serial];
        full.extend(args.iter().cloned());
        let out = self
            .runner
            .run(&adb, &full, RunOptions::new().timeout_ms(timeout_ms).cancel(cancel))
            .await?;
        if out.cancelled {
            return Err(AppError::cancelled());
        }
        if out.timed_out {
            return Err(AppError::new("TIMEOUT", "adb 命令超时").details(out.combined).retryable());
        }
        if out.status != 0 {
            return Err(AppError::command_failed("adb", out.status, &out.combined));
        }
        Ok(out)
    }

    pub async fn list_devices(&self) -> AppResult<Vec<Device>> {
        let out = self.run_adb(&["devices".into(), "-l".into()], Some(20_000)).await?;
        let devices = parse_adb_devices(&out.stdout, &crate::db::now_iso());
        let _ = self.db.upsert_devices(&devices);
        Ok(devices)
    }

    pub async fn pair(&self, address: &str, code: &str) -> AppResult<String> {
        let address = validate_address(address, "配对地址")?;
        let code = validate_pairing_code(code)?;
        let out = self.run_adb_allow_fail(&["pair".into(), address, code.clone()], Some(60_000)).await?;
        let text = redact(out.combined.trim(), &[&code]);
        if out.status != 0 || !text.to_lowercase().contains("successfully") {
            return Err(AppError::new("PAIR_FAILED", "无线配对失败").details(text));
        }
        Ok("配对成功。配对端口与连接端口不同，请使用无线调试页面显示的连接端口。".to_string())
    }

    pub async fn connect(&self, address: &str, cancel: Option<CancelFlag>) -> AppResult<String> {
        let address = validate_address(address, "连接地址")?;
        let adb = self.adb_path()?;
        let out = self
            .runner
            .run(
                &adb,
                &["connect".into(), address],
                RunOptions::new().timeout_ms(30_000).timeout_or(cancel),
            )
            .await?;
        let text = out.combined.trim().to_string();
        if out.status != 0 || text.to_lowercase().contains("failed") || text.to_lowercase().contains("cannot") {
            return Err(AppError::new("CONNECT_FAILED", "无线连接失败").details(text));
        }
        Ok(if text.is_empty() { "连接完成".into() } else { text })
    }

    pub async fn disconnect(&self, address: Option<&str>) -> AppResult<String> {
        let mut args = vec!["disconnect".to_string()];
        if let Some(addr) = address.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let addr = validate_address(addr, "断开地址")?;
            args.push(addr);
        } else {
            return Err(AppError::invalid_input(
                "为避免误断开全部设备，请指定要断开的无线设备地址。",
            ));
        }
        let out = self.run_adb(&args, Some(30_000)).await?;
        Ok(out.combined.trim().to_string())
    }

    pub async fn server_action(&self, action: &str) -> AppResult<String> {
        let arg = match action {
            "start" => "start-server",
            "stop" => "kill-server",
            _ => return Err(AppError::invalid_input("Server 动作只支持 start 或 stop。")),
        };
        let out = self.run_adb(&[arg.to_string()], Some(30_000)).await?;
        let text = out.combined.trim();
        Ok(if text.is_empty() {
            if action == "start" { "ADB server 已启动".into() } else { "ADB server 已停止".into() }
        } else {
            text.to_string()
        })
    }

    pub async fn shell_string(&self, serial: &str, command: &str, timeout_ms: Option<u64>) -> AppResult<String> {
        let out = self
            .run_serial(serial, &["shell".into(), command.to_string()], timeout_ms)
            .await?;
        Ok(out.stdout)
    }

    pub async fn shell_simple(&self, serial: &str, words: &[&str], timeout_ms: Option<u64>) -> AppResult<String> {
        let command = words.join(" ");
        self.shell_string(serial, &command, timeout_ms).await
    }

    pub async fn list_remote(&self, serial: &str, path: &str) -> AppResult<Vec<FileItem>> {
        let normalized = normalize_remote_path(path, "/sdcard")?;
        let command = format!("ls -1Ap -- {}", shell_quote(&normalized));
        let output = self.shell_string(serial, &command, Some(30_000)).await.map_err(|err| {
            AppError::new("REMOTE_LIST_FAILED", format!("无法列出远程目录 {normalized}"))
                .details(err.details.unwrap_or(err.message))
                .hint("确认设备在线并具有该目录的读取权限")
        })?;
        Ok(parse_remote_entries(&output, &normalized))
    }

    pub async fn remote_exists(&self, serial: &str, remote_path: &str) -> AppResult<bool> {
        let path = normalize_remote_path(remote_path, "/")?;
        let command = format!("test -e {} && echo __YES__ || echo __NO__", shell_quote(&path));
        let out = self.shell_string(serial, &command, Some(15_000)).await?;
        Ok(out.contains("__YES__"))
    }

    pub async fn push(
        &self,
        serial: &str,
        local_paths: &[String],
        remote_directory: &str,
        conflict: &str,
        cancel: Option<CancelFlag>,
    ) -> AppResult<Vec<FileOpResult>> {
        if local_paths.is_empty() {
            return Err(AppError::invalid_input("请至少选择一个要推送的本地文件。"));
        }
        let dest = normalize_remote_path(remote_directory, "/sdcard/Download")?;
        let conflict = validate_conflict(conflict)?;
        let mut results = Vec::new();
        for local in local_paths {
            let local_path = PathBuf::from(local);
            if !local_path.is_file() {
                results.push(FileOpResult {
                    path: local.clone(),
                    ok: false,
                    message: "本地文件不存在或不是文件".into(),
                    output_path: None,
                });
                continue;
            }
            let name = local_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let remote_existing_path = join_remote(&dest, &name);
            let exists = matches!(self.remote_exists(serial, &remote_existing_path).await, Ok(true));
            let final_remote = if exists && conflict == "skip" {
                results.push(FileOpResult {
                    path: local.clone(),
                    ok: true,
                    message: "目标已存在，已按 Skip 策略跳过".into(),
                    output_path: Some(remote_existing_path),
                });
                continue;
            } else if exists && conflict == "rename" {
                let renamed = format!("{name}.{}", chrono::Utc::now().timestamp());
                join_remote(&dest, &renamed)
            } else {
                remote_existing_path.clone()
            };
            let args = vec![
                "push".to_string(),
                local.clone(),
                dest.clone(),
            ];
            let result = match &cancel {
                Some(flag) => {
                    let adb = self.adb_path()?;
                    let s = validate_serial(serial)?;
                    let mut full = vec!["-s".to_string(), s];
                    full.extend(args.clone());
                    self.runner
                        .run(&adb, &full, RunOptions::new().timeout_ms(15 * 60_000).cancel(flag.clone()))
                        .await
                }
                None => self.run_serial(serial, &args, Some(15 * 60_000)).await,
            };
            match result {
                Ok(out) if out.cancelled => {
                    results.push(FileOpResult { path: local.clone(), ok: false, message: "已取消".into(), output_path: None });
                }
                Ok(out) => {
                    let ok = out.status == 0;
                    if ok {
                        let _ = self.db.add_recent_project("push", &final_remote, Some(serial));
                    }
                    results.push(FileOpResult {
                        path: local.clone(),
                        ok,
                        message: out.combined.trim().to_string(),
                        output_path: if ok { Some(final_remote) } else { None },
                    });
                }
                Err(err) => results.push(FileOpResult {
                    path: local.clone(),
                    ok: false,
                    message: format!("{}: {}", err.code, err.message),
                    output_path: None,
                }),
            }
        }
        Ok(results)
    }

    pub async fn pull(
        &self,
        serial: &str,
        remote_paths: &[String],
        local_directory: &str,
        conflict: &str,
        cancel: Option<CancelFlag>,
    ) -> AppResult<Vec<FileOpResult>> {
        if remote_paths.is_empty() {
            return Err(AppError::invalid_input("请至少选择一个要拉取的文件。"));
        }
        let conflict = validate_conflict(conflict)?;
        let dest_dir = PathBuf::from(local_directory);
        std::fs::create_dir_all(&dest_dir)?;
        let mut results = Vec::new();
        for remote in remote_paths {
            let normalized = normalize_remote_path(remote, "/")?;
            let name = normalized
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("pulled_file");
            let target = dest_dir.join(name);
            let final_target = if target.exists() {
                match conflict.as_str() {
                    "skip" => {
                        results.push(FileOpResult {
                            path: normalized.clone(),
                            ok: true,
                            message: "本地目标已存在，已按 Skip 策略跳过".into(),
                            output_path: Some(target.to_string_lossy().to_string()),
                        });
                        continue;
                    }
                    "rename" => unique_child_path(&dest_dir, name),
                    _ => target.clone(),
                }
            } else {
                target.clone()
            };
            let args = vec![
                "pull".to_string(),
                normalized.clone(),
                final_target.to_string_lossy().to_string(),
            ];
            let result = match &cancel {
                Some(flag) => {
                    let adb = self.adb_path()?;
                    let s = validate_serial(serial)?;
                    let mut full = vec!["-s".to_string(), s];
                    full.extend(args.clone());
                    self.runner
                        .run(&adb, &full, RunOptions::new().timeout_ms(15 * 60_000).cancel(flag.clone()))
                        .await
                }
                None => self.run_serial(serial, &args, Some(15 * 60_000)).await,
            };
            match result {
                Ok(out) if out.cancelled => {
                    results.push(FileOpResult { path: normalized, ok: false, message: "已取消".into(), output_path: None });
                }
                Ok(out) => {
                    let ok = out.status == 0 && final_target.exists();
                    if ok {
                        let _ = self.db.add_recent_project("pull", &final_target.to_string_lossy(), Some(serial));
                    }
                    results.push(FileOpResult {
                        path: normalized,
                        ok,
                        message: if out.combined.trim().is_empty() {
                            if ok { "完成".into() } else { "失败".into() }
                        } else {
                            out.combined.trim().to_string()
                        },
                        output_path: if ok { Some(final_target.to_string_lossy().to_string()) } else { None },
                    });
                }
                Err(err) => results.push(FileOpResult {
                    path: normalized,
                    ok: false,
                    message: format!("{}: {}", err.code, err.message),
                    output_path: None,
                }),
            }
        }
        Ok(results)
    }

    pub async fn install(&self, serial: &str, apk: &str) -> AppResult<String> {
        let path = Path::new(apk);
        if !path.is_file() || path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some("apk".into()) {
            return Err(AppError::invalid_input("请选择一个存在的 .apk 文件。"));
        }
        let out = self
            .run_serial(serial, &["install".into(), "-r".into(), apk.to_string()], Some(10 * 60_000))
            .await?;
        let text = out.combined.trim().to_string();
        if !text.contains("Success") {
            return Err(AppError::new("INSTALL_FAILED", "APK 安装未报告成功").details(text));
        }
        Ok(text)
    }

    pub async fn install_multiple(&self, serial: &str, apks: &[String]) -> AppResult<String> {
        if apks.is_empty() {
            return Err(AppError::invalid_input("请选择同属一套的 APK 文件。"));
        }
        for apk in apks {
            let path = Path::new(apk);
            if !path.is_file() {
                return Err(AppError::invalid_input(format!("APK 不存在：{apk}")));
            }
        }
        let mut args = vec!["install-multiple".to_string(), "-r".to_string()];
        args.extend(apks.iter().cloned());
        let out = self.run_serial(serial, &args, Some(10 * 60_000)).await?;
        let text = out.combined.trim().to_string();
        if !text.contains("Success") {
            return Err(AppError::new("INSTALL_FAILED", "Split APK 安装未报告成功").details(text));
        }
        Ok(text)
    }

    pub async fn device_info(&self, serial: &str) -> AppResult<DeviceInfo> {
        let serial = validate_serial(serial)?;
        let (model, manufacturer, android_version, sdk, abis) = tokio::join!(
            getprop(self, &serial, "ro.product.model"),
            getprop(self, &serial, "ro.product.manufacturer"),
            getprop(self, &serial, "ro.build.version.release"),
            getprop(self, &serial, "ro.build.version.sdk"),
            getprop(self, &serial, "ro.product.cpu.abilist"),
        );
        let battery_raw = self
            .shell_string(&serial, "dumpsys battery", Some(15_000))
            .await
            .unwrap_or_default();
        let battery_level = extract_field(&battery_raw, "level");
        let battery_status = extract_field(&battery_raw, "status");
        let meminfo = self
            .shell_string(&serial, "cat /proc/meminfo", Some(15_000))
            .await
            .unwrap_or_default();
        let memory_total = meminfo
            .lines()
            .find(|l| l.starts_with("MemTotal:"))
            .map(|l| l.trim().to_string());
        let storage = self
            .shell_string(&serial, "df -h /data", Some(15_000))
            .await
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Ok(DeviceInfo {
            serial,
            model,
            manufacturer,
            android_version,
            sdk,
            abis,
            battery_level,
            battery_status,
            memory_total,
            storage,
            raw: None,
        })
    }

    pub async fn reboot(&self, serial: &str, mode: &str, confirmed: bool) -> AppResult<String> {
        if !confirmed {
            return Err(AppError::invalid_input("重启设备需要明确确认。"));
        }
        let arg = match mode {
            "system" | "" => None,
            "recovery" => Some("recovery"),
            "bootloader" => Some("bootloader"),
            _ => return Err(AppError::invalid_input("重启模式必须是 system、recovery 或 bootloader。")),
        };
        let mut args = vec!["reboot".to_string()];
        if let Some(m) = arg {
            args.push(m.to_string());
        }
        self.run_serial(serial, &args, Some(30_000)).await?;
        Ok(format!("已向设备 {serial} 发送重启指令（{mode}）。设备将短暂离线。"))
    }

    pub async fn root_status(&self, serial: &str, try_su: bool) -> AppResult<serde_json::Value> {
        let id_out = self.shell_string(serial, "id", Some(10_000)).await?;
        let shell_uid_is_root = id_out.contains("uid=0");
        let mut su_available = false;
        let mut su_output = None;
        if try_su && !shell_uid_is_root {
            if let Ok(out) = self
                .shell_string(serial, &format!("su -c {}", shell_quote("id")), Some(15_000))
                .await
            {
                if out.contains("uid=0") {
                    su_available = true;
                    su_output = Some(out.trim().to_string());
                }
            }
        }
        Ok(serde_json::json!({
            "serial": serial,
            "shellRoot": shell_uid_is_root,
            "suAvailable": su_available,
            "summary": if shell_uid_is_root { "adb shell 以 root 身份运行" } else if su_available { "su 可用（需用户主动授权）" } else { "非 root / su 不可用或未授权" },
            "suOutput": su_output,
        }))
    }

    pub async fn screenshot_bytes(&self, serial: &str) -> AppResult<Vec<u8>> {
        // exec-out avoids PTY CRLF translation.
        let serial = validate_serial(serial)?;
        let adb = self.adb_path()?;
        let out = self
            .runner
            .run_raw(
                &adb,
                &[
                    "-s".into(),
                    serial,
                    "exec-out".into(),
                    "screencap".into(),
                    "-p".into(),
                ],
                RunOptions::new().timeout_ms(30_000).output_limit(64 * 1024 * 1024),
            )
            .await?;
        if out.status != 0 {
            return Err(AppError::command_failed("adb", out.status, &out.combined_text()));
        }
        if out.cancelled {
            return Err(AppError::cancelled());
        }
        Ok(out.stdout)
    }
}

trait RunOptionsExt {
    fn timeout_or(self, cancel: Option<CancelFlag>) -> Self;
}

impl RunOptionsExt for RunOptions {
    fn timeout_or(mut self, cancel: Option<CancelFlag>) -> Self {
        self.cancel = cancel;
        self
    }
}

fn validate_conflict(conflict: &str) -> AppResult<String> {
    match conflict {
        "skip" | "rename" | "overwrite" | "" => Ok(if conflict.is_empty() { "overwrite" } else { conflict }.to_string()),
        _ => Err(AppError::invalid_input("冲突策略只支持 skip、rename、overwrite。")),
    }
}

async fn getprop(adb: &AdbService, serial: &str, prop: &str) -> Option<String> {
    let out = adb
        .shell_string(serial, &format!("getprop {}", shell_quote(prop)), Some(15_000))
        .await
        .unwrap_or_default();
    let v = out.trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

fn extract_field(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(&format!("{key}:")) {
            let value = rest.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::process::tests::FakeRunner;
    use crate::runtime::process::RawOutput;

    async fn setup(responses: Vec<RawOutput>) -> (AdbService, Arc<FakeRunner>, tempfile::TempDir) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let fake = Arc::new(FakeRunner::new(responses));
        let registry = Arc::new(ToolRegistry::new(db.clone(), fake.clone()));
        let tmp = tempfile::tempdir().unwrap();
        let adb = tmp.path().join("adb");
        std::fs::write(&adb, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        registry.set_manual_path(ToolKind::Adb, Some(adb.to_str().unwrap())).unwrap();
        let service = AdbService::new(fake.clone(), registry, db);
        (service, fake, tmp)
    }

    #[tokio::test]
    async fn lists_devices_and_handles_daemon_noise() {
        let raw = "* daemon started successfully\nList of devices attached\nSERIAL1\tdevice model:Pixel_9\nR58\tunauthorized usb:1-1\n";
        let (service, fake, _tmp) = setup(vec![FakeRunner::raw_ok(raw)]).await;
        let devices = service.list_devices().await.unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].model.as_deref(), Some("Pixel 9"));
        assert_eq!(devices[1].state, "unauthorized");
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls[0].1, vec!["devices", "-l"]);
    }

    #[tokio::test]
    async fn pair_failure_redacts_one_time_code_in_error() {
        let code = "654321";
        let (service, fake, _tmp) = setup(vec![FakeRunner::raw_fail(
            1,
            "Failed: Wrong password or connection was dropped for 654321".to_string(),
        )])
        .await;
        let err = service
            .pair("192.168.1.20:37123", code)
            .await
            .unwrap_err();
        let text = format!("{} {:?}", err.message, err.details);
        assert!(!text.contains(code), "pairing code leaked into error: {text}");
        assert!(text.contains("[REDACTED]"));
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls[0].1, vec!["pair", "192.168.1.20:37123", code]);
    }

    #[tokio::test]
    async fn list_remote_quotes_special_characters_as_single_shell_argument() {
        let (service, fake, _tmp) = setup(vec![FakeRunner::raw_ok("照片/\nreadme.txt\r\n")]).await;
        let entries = service.list_remote("SERIAL1", "/sdcard/a'b c").await.unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_directory);
        assert_eq!(entries[0].path, "/sdcard/a'b c/照片");
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls[0].1[0], "-s");
        assert_eq!(calls[0].1[1], "SERIAL1");
        assert_eq!(calls[0].1[2], "shell");
        assert_eq!(calls[0].1[3], "ls -1Ap -- '/sdcard/a'\\''b c'");
        assert_eq!(calls[0].1.len(), 4, "shell command must be one argv element, not host shell");
    }

    #[tokio::test]
    async fn push_passes_unicode_and_space_paths_verbatim_as_argv() {
        let (service, fake, tmp) = setup(vec![
            FakeRunner::raw_ok("__NO__\n"),
            FakeRunner::raw_ok("1 file pushed, 0 skipped.\n"),
        ])
        .await;
        let local = tmp.path().join("照片 a'b.txt");
        std::fs::write(&local, "hello").unwrap();
        let results = service
            .push(
                "SERIAL1",
                &[local.to_string_lossy().to_string()],
                "/sdcard/Download",
                "overwrite",
                None,
            )
            .await
            .unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].ok, "{:?}", results[0]);
        let calls = fake.calls.lock().unwrap();
        let push_call = &calls[1].1;
        assert_eq!(push_call[0], "-s");
        assert_eq!(push_call[1], "SERIAL1");
        assert_eq!(push_call[2], "push");
        assert_eq!(push_call[3], local.to_string_lossy());
        assert_eq!(push_call[4], "/sdcard/Download");
    }

    #[tokio::test]
    async fn rejects_invalid_serial_before_spawning() {
        let (service, fake, _tmp) = setup(vec![]).await;
        let err = service
            .run_serial("-s", &["shell".into(), "id".into()], None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "INVALID_INPUT");
        assert_eq!(fake.call_count(), 0);
    }

    #[tokio::test]
    async fn pull_skip_policy_does_not_overwrite_or_call_adb() {
        let (service, fake, tmp) = setup(vec![]).await;
        let dest = tmp.path().join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("data.txt"), "original").unwrap();
        let results = service
            .pull(
                "SERIAL1",
                &["/sdcard/data.txt".into()],
                dest.to_str().unwrap(),
                "skip",
                None,
            )
            .await
            .unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].ok);
        assert!(results[0].message.contains("Skip"));
        assert_eq!(std::fs::read_to_string(dest.join("data.txt")).unwrap(), "original");
        assert_eq!(fake.call_count(), 0);
    }
}
