use crate::db::Database;
use crate::domain::FileOpResult;
use crate::error::{AppError, AppResult};
use crate::runtime::process::{CancelFlag, RunOptions, Runner};
use crate::security::{join_remote, normalize_remote_path, shell_quote, unique_child_path, validate_serial};
use crate::services::adb::AdbService;
use crate::services::files::home_dir;
use crate::services::tools::{ToolKind, ToolRegistry};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

pub struct MediaService {
    adb: Arc<AdbService>,
    runner: Arc<dyn Runner>,
    registry: Arc<ToolRegistry>,
    db: Arc<Database>,
    scrcpy_child: Mutex<Option<tokio::process::Child>>,
}

impl MediaService {
    pub fn new(
        adb: Arc<AdbService>,
        runner: Arc<dyn Runner>,
        registry: Arc<ToolRegistry>,
        db: Arc<Database>,
    ) -> Self {
        Self {
            adb,
            runner,
            registry,
            db,
            scrcpy_child: Mutex::new(None),
        }
    }

    pub async fn screenshot(&self, serial: &str, dest_dir: &str) -> AppResult<FileOpResult> {
        let dest = resolve_dest_dir(dest_dir)?;
        let bytes = self.adb.screenshot_bytes(serial).await?;
        if !is_valid_png(&bytes) {
            return Err(AppError::new(
                "INVALID_SCREENSHOT",
                "设备返回的截图数据不是有效的 PNG（可能为空或编码失败）。",
            )
            .details(format!("收到 {} 字节", bytes.len())));
        }
        let name = format!("screenshot-{}.png", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let path = unique_child_path(&dest, &name);
        std::fs::write(&path, &bytes)?;
        let path_str = path.to_string_lossy().to_string();
        let _ = self.db.add_media_history(
            serial,
            &path_str,
            "screenshot",
            &serde_json::json!({ "size": bytes.len() }),
        );
        Ok(FileOpResult {
            path: path_str.clone(),
            ok: true,
            message: format!("截图已保存（{} 字节）", bytes.len()),
            output_path: Some(path_str),
        })
    }

    pub async fn latest_screenshots(
        &self,
        serial: &str,
        remote_dir: &str,
        count: u32,
        dest_dir: &str,
    ) -> AppResult<Vec<FileOpResult>> {
        let serial = validate_serial(serial)?;
        let dir = normalize_remote_path(remote_dir, "/sdcard/Pictures/Screenshots")?;
        let safe_count = count.clamp(1, 50) as usize;
        let command = format!("ls -1t -- {}", shell_quote(&dir));
        let out = self.adb.shell_string(&serial, &command, Some(30_000)).await?;
        let image_exts = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];
        let candidates: Vec<String> = out
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|name| !name.is_empty() && name != "." && name != "..")
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| image_exts.contains(&e.to_lowercase().as_str()))
                    .unwrap_or(false)
            })
            .take(safe_count)
            .map(|name| join_remote(&dir, &name))
            .collect();
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let dest = resolve_dest_dir(dest_dir)?;
        let results = self
            .adb
            .pull(&serial, &candidates, &dest.to_string_lossy(), "rename", None)
            .await?;
        for r in &results {
            if r.ok {
                if let Some(p) = &r.output_path {
                    let _ = self.db.add_media_history(&serial, p, "screenshot-pull", &serde_json::json!({}));
                }
            }
        }
        Ok(results)
    }

    pub async fn record(
        &self,
        serial: &str,
        dest_dir: &str,
        duration_sec: u32,
        bitrate: u32,
        cancel: Option<CancelFlag>,
    ) -> AppResult<FileOpResult> {
        let serial = validate_serial(serial)?;
        let duration = duration_sec.clamp(1, 180);
        let bitrate = bitrate.clamp(1_000_000, 50_000_000);
        let dest = resolve_dest_dir(dest_dir)?;
        let remote = format!(
            "/sdcard/Download/screenrecord-{}.mp4",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let command = format!(
            "screenrecord --time-limit {duration} --bit-rate {bitrate} --verbose {}",
            shell_quote(&remote)
        );
        let args = vec!["-s".to_string(), serial.clone(), "shell".to_string(), command];
        let adb = self.adb.adb_path()?;
        let mut opts = RunOptions::new()
            .timeout_ms((duration as u64 + 15) * 1000)
            .output_limit(512 * 1024);
        if let Some(flag) = cancel {
            opts = opts.cancel(flag);
        }
        let out = self.runner.run(&adb, &args, opts).await?;
        if out.cancelled {
            let _ = self
                .adb
                .shell_string(&serial, &format!("rm -f -- {}", shell_quote(&remote)), Some(10_000))
                .await;
            return Err(AppError::cancelled().details("录屏已取消，已尝试清理远端临时文件。"));
        }
        if out.timed_out {
            let _ = self
                .adb
                .shell_string(&serial, &format!("rm -f -- {}", shell_quote(&remote)), Some(10_000))
                .await;
            return Err(AppError::new("RECORD_TIMEOUT", "录屏进程超时，已清理远端临时文件。").details(out.combined));
        }
        if out.status != 0 {
            return Err(AppError::command_failed("screenrecord", out.status, &out.combined));
        }
        let results = self
            .adb
            .pull(&serial, &[remote.clone()], &dest.to_string_lossy(), "rename", None)
            .await;
        let _ = self
            .adb
            .shell_string(&serial, &format!("rm -f -- {}", shell_quote(&remote)), Some(10_000))
            .await;
        let results = results?;
        let first = results.into_iter().next().unwrap_or(FileOpResult {
            path: remote,
            ok: false,
            message: "录屏已结束但未生成拉取结果".into(),
            output_path: None,
        });
        if first.ok {
            if let Some(path) = &first.output_path {
                let _ = self.db.add_media_history(&serial, path, "screenrecord", &serde_json::json!({ "durationSec": duration }));
            }
        }
        Ok(first)
    }

    pub async fn scrcpy_start(&self, serial: &str, extra_args: &[String]) -> AppResult<String> {
        let serial = validate_serial(serial)?;
        let scrcpy = self.registry.require(ToolKind::Scrcpy)?;
        let allowed_prefixes = [
            "--video-bit-rate=", "--max-size=", "--max-fps=", "--video-codec=", "--display-id=",
        ];
        let mut args: Vec<String> = vec!["-s".into(), serial.clone()];
        for arg in extra_args {
            if !allowed_prefixes.iter().any(|p| arg.starts_with(p)) {
                return Err(AppError::invalid_input(format!("不支持的 scrcpy 参数：{arg}")));
            }
        }
        args.extend(extra_args.iter().cloned());
        {
            let mut guard = self.scrcpy_child.lock().await;
            if let Some(child) = guard.as_mut() {
                if child.try_wait().ok().flatten().is_none() {
                    return Err(AppError::new("SCRCPY_RUNNING", "scrcpy 投屏已在运行，请先停止当前会话。"));
                }
            }
        }
        let child = tokio::process::Command::new(&scrcpy)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| AppError::new("SCRCPY_START_FAILED", format!("无法启动 scrcpy：{e}")))?;
        *self.scrcpy_child.lock().await = Some(child);
        Ok(format!("scrcpy 已启动（设备 {serial}）"))
    }

    pub async fn scrcpy_stop(&self) -> AppResult<String> {
        let mut guard = self.scrcpy_child.lock().await;
        if let Some(mut child) = guard.take() {
            let _ = child.kill().await;
            Ok("已停止 scrcpy".into())
        } else {
            Ok("没有正在运行的 scrcpy 会话".into())
        }
    }

    pub async fn ocr(&self, image_path: &str) -> AppResult<String> {
        let path = PathBuf::from(image_path.trim());
        if !path.is_file() {
            return Err(AppError::invalid_input("OCR 图片文件不存在。"));
        }
        let tesseract = self.registry.resolve(ToolKind::Ocr).ok_or_else(|| {
            AppError::tool_missing("Tesseract OCR")
                .hint("在 Settings 安装 tesseract 后重试；图片不会自动上传")
        })?;
        let out = self
            .runner
            .run(
                &tesseract,
                &[
                    path.to_string_lossy().to_string(),
                    "stdout".into(),
                    "-l".into(),
                    "chi_sim+eng".into(),
                ],
                RunOptions::new().timeout_ms(120_000).output_limit(2 * 1024 * 1024),
            )
            .await?;
        if out.status != 0 {
            return Err(AppError::command_failed("tesseract", out.status, &out.combined));
        }
        Ok(out.stdout.trim().to_string())
    }

    pub fn history(&self, limit: i64) -> AppResult<Vec<serde_json::Value>> {
        self.db.list_media_history(limit)
    }
}

pub fn is_valid_png(bytes: &[u8]) -> bool {
    const PNG_SIG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.len() > 8 && bytes.starts_with(&PNG_SIG)
}

fn resolve_dest_dir(dest: &str) -> AppResult<PathBuf> {
    let trimmed = dest.trim();
    let dir = if trimmed.is_empty() {
        home_dir()
            .map(|h| h.join("Downloads"))
            .ok_or_else(|| AppError::new("NO_HOME", "无法确定默认下载目录。"))?
    } else {
        PathBuf::from(trimmed)
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::process::tests::FakeRunner;
    use crate::runtime::process::RawOutput;
    use crate::services::adb::AdbService;
    use crate::services::tools::ToolKind;

    fn png_bytes() -> Vec<u8> {
        let mut v = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        v.extend_from_slice(b"fake-png-payload");
        v
    }

    async fn media_setup(response: RawOutput) -> (MediaService, Arc<Database>, tempfile::TempDir) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let fake = Arc::new(FakeRunner::new(vec![response]));
        let registry = Arc::new(ToolRegistry::new(db.clone(), fake.clone()));
        let tmp = tempfile::tempdir().unwrap();
        let adb_path = tmp.path().join("adb");
        std::fs::write(&adb_path, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&adb_path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        registry.set_manual_path(ToolKind::Adb, Some(adb_path.to_str().unwrap())).unwrap();
        let adb = Arc::new(AdbService::new(fake.clone(), registry.clone(), db.clone()));
        let media = MediaService::new(adb, fake, registry, db.clone());
        (media, db, tmp)
    }

    #[test]
    fn validates_png_signature() {
        assert!(is_valid_png(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00]));
        assert!(!is_valid_png(b"not a png"));
        assert!(!is_valid_png(&[]));
    }

    #[tokio::test]
    async fn screenshot_captures_screencap_and_writes_valid_png() {
        let (media, db, tmp) = media_setup(FakeRunner::raw_ok(png_bytes())).await;
        let dest = tmp.path().join("shots");
        let result = media.screenshot("SERIAL1", dest.to_str().unwrap()).await.unwrap();
        assert!(result.ok);
        let path = result.output_path.unwrap();
        let written = std::fs::read(&path).unwrap();
        assert!(is_valid_png(&written));
        assert!(path.ends_with(".png"));
        assert_eq!(db.list_media_history(10).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn screenshot_rejects_non_png_stream() {
        let (media, _db, tmp) = media_setup(FakeRunner::raw_ok("not a png")).await;
        let err = media.screenshot("SERIAL1", tmp.path().to_str().unwrap()).await.unwrap_err();
        assert_eq!(err.code, "INVALID_SCREENSHOT");
    }
}
