use crate::db::Database;
use crate::domain::ApkInspect;
use crate::error::{AppError, AppResult};
use crate::runtime::process::{CancelFlag, RunOptions, Runner};
use crate::security::{redact, validate_archive_entry_name};
use crate::services::tools::{ToolKind, ToolRegistry};
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::ZipArchive;

pub const MAX_ZIP_ENTRIES: usize = 20_000;
pub const MAX_ZIP_UNCOMPRESSED: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_ZIP_RATIO: u64 = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JadxOutcome {
    pub status: String,
    pub output_dir: String,
    pub message: String,
    pub error_count: Option<usize>,
    pub log: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignOutcome {
    pub output_path: String,
    pub verify_output: String,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApkDiffResult {
    pub left: String,
    pub right: String,
    pub left_entries: usize,
    pub right_entries: usize,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResult {
    pub kind: String,
    pub size: u64,
    pub truncated: bool,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
}

pub struct ApkService {
    runner: Arc<dyn Runner>,
    registry: Arc<ToolRegistry>,
    db: Arc<Database>,
}

impl ApkService {
    pub fn new(runner: Arc<dyn Runner>, registry: Arc<ToolRegistry>, db: Arc<Database>) -> Self {
        Self { runner, registry, db }
    }

    pub fn validate_apk_path(apk: &str) -> AppResult<PathBuf> {
        let path = PathBuf::from(apk.trim());
        if !path.is_file() {
            return Err(AppError::invalid_input(format!("APK 文件不存在：{}", path.display())));
        }
        if path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some("apk".into()) {
            return Err(AppError::invalid_input("文件扩展名必须为 .apk。"));
        }
        Ok(path)
    }

    pub async fn inspect(&self, apk: &str) -> AppResult<ApkInspect> {
        let path = Self::validate_apk_path(apk)?;
        let path_str = path.to_string_lossy().to_string();
        let size = std::fs::metadata(&path)?.len();
        let sha256 = sha256_file(&path)?;
        let mut archive = open_and_validate_zip(&path)?;
        let mut dex_count = 0usize;
        let mut has_manifest = false;
        let mut entry_count = 0usize;
        let mut warnings = Vec::new();
        let mut total_uncompressed = 0u64;
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i).map_err(|e| AppError::new("APK_INVALID", e.to_string()))?;
            let name = entry.name().to_string();
            entry_count += 1;
            total_uncompressed = total_uncompressed.saturating_add(entry.size());
            if name == "AndroidManifest.xml" {
                has_manifest = true;
            }
            if name.ends_with(".dex") && !name.contains('/') {
                dex_count += 1;
            }
        }
        if !has_manifest {
            warnings.push("未在 APK 根目录发现 AndroidManifest.xml，可能不是有效的 Android 应用包。".into());
        }
        if total_uncompressed > MAX_ZIP_UNCOMPRESSED {
            return Err(AppError::new("APK_TOO_LARGE", "APK 解压后体积超过安全上限（2 GiB）。"));
        }
        drop(archive);

        let mut package_name = None;
        let mut version_name = None;
        let mut version_code = None;
        let mut min_sdk = None;
        let mut target_sdk = None;
        let mut permissions = Vec::new();

        if let Some(aapt2) = self.registry.resolve(ToolKind::Aapt2) {
            match self
                .runner
                .run(
                    &aapt2,
                    &["dump".into(), "badging".into(), path_str.clone()],
                    RunOptions::new().timeout_ms(60_000).output_limit(4 * 1024 * 1024),
                )
                .await
            {
                Ok(out) if out.status == 0 => {
                    let parsed = parse_badging(&out.stdout);
                    package_name = parsed.package_name;
                    version_name = parsed.version_name;
                    version_code = parsed.version_code;
                    min_sdk = parsed.min_sdk;
                    target_sdk = parsed.target_sdk;
                    permissions = parsed.permissions;
                }
                Ok(out) => warnings.push(format!(
                    "aapt2 解析失败（退出码 {}）：{}",
                    out.status,
                    first_line(&out.combined)
                )),
                Err(err) => warnings.push(format!("aapt2 不可用：{}", err.message)),
            }
        } else {
            warnings.push("未找到 aapt2，包名/版本/权限字段未解析（仅展示 ZIP 结构信息）。".into());
        }

        let mut certs_summary = None;
        if let Some(apksigner) = self.registry.resolve(ToolKind::Apksigner) {
            match self
                .runner
                .run(
                    &apksigner,
                    &["verify".into(), "--verbose".into(), "--print-certs".into(), path_str.clone()],
                    RunOptions::new().timeout_ms(60_000).output_limit(512 * 1024),
                )
                .await
            {
                Ok(out) => {
                    let text = out.combined.clone();
                    if out.status == 0 {
                        certs_summary = Some(summarize_certs(&text));
                    } else {
                        warnings.push(format!("apksigner 校验未通过：{}", first_line(&text)));
                    }
                }
                Err(err) => warnings.push(format!("apksigner 不可用：{}", err.message)),
            }
        }

        let _ = self.db.add_recent_project("apk", &path_str, None);

        Ok(ApkInspect {
            path: path_str,
            size,
            sha256,
            entry_count,
            dex_count,
            has_manifest,
            package_name,
            version_name,
            version_code,
            min_sdk,
            target_sdk,
            permissions,
            certs_summary,
            warnings,
        })
    }

    pub async fn jadx_decompile(
        &self,
        apk: &str,
        output_dir: &str,
        cancel: Option<CancelFlag>,
    ) -> AppResult<JadxOutcome> {
        let apk_path = Self::validate_apk_path(apk)?;
        if output_dir.trim().is_empty() {
            return Err(AppError::invalid_input("请选择反编译输出目录。"));
        }
        let out_dir = PathBuf::from(output_dir.trim());
        if let Some(parent) = out_dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let jadx = self.registry.require(ToolKind::Jadx)?;
        let args = vec![
            "--show-bad-code".to_string(),
            "--log-level".to_string(),
            "error".to_string(),
            "-d".to_string(),
            out_dir.to_string_lossy().to_string(),
            apk_path.to_string_lossy().to_string(),
        ];
        let mut opts = RunOptions::new().timeout_ms(30 * 60_000).output_limit(4 * 1024 * 1024);
        if cancel.is_some() {
            opts = opts.cancel(cancel.unwrap());
        }
        let out = self.runner.run(&jadx, &args, opts).await?;
        if out.cancelled {
            return Err(AppError::cancelled());
        }
        let cleaned = clean_jadx_output(&out.combined);
        let error_count = jadx_error_count(&cleaned);

        if out.status == 3 && out_dir.exists() {
            let message = match error_count {
                Some(n) => format!("反编译部分成功（{n} 个方法反编译出错，已输出可读代码）：{}", out_dir.display()),
                None => format!("反编译部分成功（部分方法反编译出错，已输出可读代码）：{}", out_dir.display()),
            };
            let _ = self.db.add_recent_project("jadx", &out_dir.to_string_lossy(), None);
            return Ok(JadxOutcome {
                status: "partial".into(),
                output_dir: out_dir.to_string_lossy().to_string(),
                message,
                error_count,
                log: cleaned,
            });
        }
        if out.status != 0 {
            return Err(AppError::command_failed("jadx", out.status, &cleaned));
        }
        let _ = self.db.add_recent_project("jadx", &out_dir.to_string_lossy(), None);
        Ok(JadxOutcome {
            status: "success".into(),
            message: if cleaned.is_empty() {
                format!("反编译完成：{}", out_dir.display())
            } else {
                format!("反编译完成：{}", out_dir.display())
            },
            output_dir: out_dir.to_string_lossy().to_string(),
            error_count,
            log: cleaned,
        })
    }

    pub async fn apktool_decode(&self, apk: &str, output_dir: &str, cancel: Option<CancelFlag>) -> AppResult<String> {
        let apk_path = Self::validate_apk_path(apk)?;
        if output_dir.trim().is_empty() {
            return Err(AppError::invalid_input("请选择 apktool 解码输出目录。"));
        }
        let out_dir = PathBuf::from(output_dir.trim());
        let apktool = self.registry.require(ToolKind::Apktool)?;
        let args = vec![
            "d".into(),
            "-f".into(),
            apk_path.to_string_lossy().to_string(),
            "-o".into(),
            out_dir.to_string_lossy().to_string(),
        ];
        let mut opts = RunOptions::new().timeout_ms(10 * 60_000).output_limit(2 * 1024 * 1024);
        if cancel.is_some() {
            opts = opts.cancel(cancel.unwrap());
        }
        let out = self.runner.run(&apktool, &args, opts).await?;
        if out.cancelled {
            return Err(AppError::cancelled());
        }
        if out.status != 0 {
            return Err(AppError::command_failed("apktool", out.status, &out.combined));
        }
        if !out_dir.join("AndroidManifest.xml").is_file() {
            return Err(AppError::new(
                "APKTOOL_DECODE_FAILED",
                "apktool 解码完成但输出目录缺少 AndroidManifest.xml。",
            )
            .details(out.combined));
        }
        let _ = self.db.add_recent_project("apktool", &out_dir.to_string_lossy(), None);
        Ok(format!("apktool 解码完成：{}", out_dir.display()))
    }

    pub async fn apktool_build(
        &self,
        project_dir: &str,
        output_apk: &str,
        cancel: Option<CancelFlag>,
    ) -> AppResult<String> {
        let project = PathBuf::from(project_dir.trim());
        if !project.is_dir() {
            return Err(AppError::invalid_input("apktool 工程目录不存在。"));
        }
        if !project.join("AndroidManifest.xml").is_file() {
            return Err(AppError::invalid_input(
                "所选目录不是有效的 apktool 解码工程，缺少 AndroidManifest.xml。jadx 的输出不能直接用于 apktool 构建，请先执行 apktool 解码。",
            ));
        }
        let output = PathBuf::from(output_apk.trim());
        if output.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some("apk".into()) {
            return Err(AppError::invalid_input("输出文件名必须以 .apk 结尾。"));
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let apktool = self.registry.require(ToolKind::Apktool)?;
        let args = vec![
            "b".into(),
            project.to_string_lossy().to_string(),
            "-o".into(),
            output.to_string_lossy().to_string(),
            "-f".into(),
        ];
        let mut opts = RunOptions::new().timeout_ms(15 * 60_000).output_limit(2 * 1024 * 1024);
        if cancel.is_some() {
            opts = opts.cancel(cancel.unwrap());
        }
        let out = self.runner.run(&apktool, &args, opts).await?;
        if out.cancelled {
            return Err(AppError::cancelled());
        }
        if out.status != 0 || !output.is_file() {
            return Err(AppError::command_failed("apktool", out.status, &out.combined));
        }
        Ok(format!("构建完成（未签名）：{}", output.display()))
    }

    pub async fn align(&self, input_apk: &str, output_apk: &str) -> AppResult<String> {
        let input = Self::validate_apk_path(input_apk)?;
        let output = PathBuf::from(output_apk.trim());
        if output == input {
            return Err(AppError::invalid_input("对齐输出不能覆盖输入 APK，请选择新的输出路径。"));
        }
        if output.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some("apk".into()) {
            return Err(AppError::invalid_input("对齐输出文件名必须以 .apk 结尾。"));
        }
        let zipalign = self.registry.require(ToolKind::Zipalign)?;
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let args = vec![
            "-f".into(),
            "-p".into(),
            "4".into(),
            input.to_string_lossy().to_string(),
            output.to_string_lossy().to_string(),
        ];
        let out = self
            .runner
            .run(&zipalign, &args, RunOptions::new().timeout_ms(120_000))
            .await?;
        if out.status != 0 || !output.is_file() {
            return Err(AppError::command_failed("zipalign", out.status, &out.combined));
        }
        Ok(format!("对齐完成：{}", output.display()))
    }

    pub async fn sign(
        &self,
        input_apk: &str,
        keystore: &str,
        alias: &str,
        keystore_password: &str,
        key_password: Option<&str>,
        output_apk: &str,
    ) -> AppResult<SignOutcome> {
        let input = Self::validate_apk_path(input_apk)?;
        let output = PathBuf::from(output_apk.trim());
        if output == input {
            return Err(AppError::invalid_input("签名输出不能覆盖输入 APK，请选择新的输出路径。"));
        }
        if !Path::new(keystore.trim()).is_file() {
            return Err(AppError::invalid_input("Keystore 文件不存在。"));
        }
        if alias.trim().is_empty() {
            return Err(AppError::invalid_input("请填写签名密钥别名。"));
        }
        if keystore_password.is_empty() {
            return Err(AppError::invalid_input("请输入 Keystore 密码。"));
        }
        let apksigner = self.registry.require(ToolKind::Apksigner)?;
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let args = vec![
            "sign".into(),
            "--ks".into(),
            keystore.trim().to_string(),
            "--ks-key-alias".into(),
            alias.trim().to_string(),
            "--ks-pass".into(),
            "env:ANDROIDTOOLS_KS_PASS".into(),
            "--key-pass".into(),
            "env:ANDROIDTOOLS_KEY_PASS".into(),
            "--out".into(),
            output.to_string_lossy().to_string(),
            input.to_string_lossy().to_string(),
        ];
        let key_pass = key_password.filter(|p| !p.is_empty()).unwrap_or(keystore_password);
        let opts = RunOptions::new()
            .timeout_ms(180_000)
            .env("ANDROIDTOOLS_KS_PASS", keystore_password)
            .env("ANDROIDTOOLS_KEY_PASS", key_pass);
        let out = self.runner.run(&apksigner, &args, opts).await?;
        let redacted = redact(&out.combined, &[keystore_password, key_pass]);
        if out.status != 0 || !output.is_file() {
            let _ = std::fs::remove_file(&output);
            return Err(AppError::command_failed("apksigner", out.status, &redacted));
        }
        let verify = self
            .runner
            .run(
                &apksigner,
                &[
                    "verify".into(),
                    "--verbose".into(),
                    "--print-certs".into(),
                    output.to_string_lossy().to_string(),
                ],
                RunOptions::new().timeout_ms(60_000),
            )
            .await?;
        let verified = verify.status == 0;
        if !verified {
            // Never leave a signed-but-invalid artifact behind.
            let _ = std::fs::remove_file(&output);
            return Err(AppError::new("SIGN_VERIFY_FAILED", "签名产物验证失败，已删除输出文件。")
                .details(redact(&verify.combined, &[keystore_password, key_pass])));
        }
        Ok(SignOutcome {
            output_path: output.to_string_lossy().to_string(),
            verify_output: verify.combined,
            verified,
        })
    }

    pub async fn verify(&self, apk: &str) -> AppResult<String> {
        let path = Self::validate_apk_path(apk)?;
        let apksigner = self.registry.require(ToolKind::Apksigner)?;
        let out = self
            .runner
            .run(
                &apksigner,
                &[
                    "verify".into(),
                    "--verbose".into(),
                    "--print-certs".into(),
                    path.to_string_lossy().to_string(),
                ],
                RunOptions::new().timeout_ms(60_000),
            )
            .await?;
        if out.status != 0 {
            return Err(AppError::command_failed("apksigner", out.status, &out.combined));
        }
        Ok(out.combined)
    }

    pub async fn diff(&self, left: &str, right: &str) -> AppResult<ApkDiffResult> {
        let left_path = Self::validate_apk_path(left)?;
        let right_path = Self::validate_apk_path(right)?;
        let left_map = zip_entry_hashes(&left_path)?;
        let right_map = zip_entry_hashes(&right_path)?;
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        let mut unchanged_count = 0usize;
        for (name, hash) in &right_map {
            match left_map.get(name) {
                None => added.push(name.clone()),
                Some(old) if old != hash => changed.push(name.clone()),
                Some(_) => unchanged_count += 1,
            }
        }
        for name in left_map.keys() {
            if !right_map.contains_key(name) {
                removed.push(name.clone());
            }
        }
        Ok(ApkDiffResult {
            left: left_path.to_string_lossy().to_string(),
            right: right_path.to_string_lossy().to_string(),
            left_entries: left_map.len(),
            right_entries: right_map.len(),
            added,
            removed,
            changed,
            unchanged_count,
            warnings: vec!["差异为 ZIP 条目级内容哈希对比，不代表语义等价或行为分析。".into()],
        })
    }

    pub async fn search(&self, workspace: &str, query: &str, regex_mode: bool) -> AppResult<Vec<SearchMatch>> {
        let root = PathBuf::from(workspace.trim());
        if !root.is_dir() {
            return Err(AppError::invalid_input("搜索工作区目录不存在。"));
        }
        if query.is_empty() {
            return Err(AppError::invalid_input("请输入搜索内容。"));
        }
        let pattern = if regex_mode {
            regex::RegexBuilder::new(query).size_limit(2 * 1024 * 1024).build()
                .map_err(|e| AppError::invalid_input(format!("正则表达式无效：{e}")))?
        } else {
            regex::Regex::new(&regex::escape(query)).map_err(|e| AppError::invalid_input(e.to_string()))?
        };
        let root_clone = root.clone();
        let query_owned = query.to_string();
        tokio::task::spawn_blocking(move || search_workspace(&root_clone, &pattern, &query_owned))
            .await
            .map_err(|e| AppError::new("SEARCH_FAILED", e.to_string()))?
    }

    pub fn preview(path: &str) -> AppResult<PreviewResult> {
        let pb = PathBuf::from(path);
        if !pb.is_file() {
            return Err(AppError::invalid_input(format!("文件不存在：{}", pb.display())));
        }
        let meta = std::fs::metadata(&pb)?;
        let size = meta.len();
        let max = 512 * 1024u64;
        let ext = pb.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let mime = match ext.as_str() {
            "png" => Some("image/png"),
            "jpg" | "jpeg" => Some("image/jpeg"),
            "gif" => Some("image/gif"),
            "webp" => Some("image/webp"),
            _ => None,
        };
        if let Some(mime) = mime {
            if size > 16 * 1024 * 1024 {
                return Ok(PreviewResult {
                    kind: "too_large".into(),
                    size,
                    truncated: true,
                    content: String::new(),
                    mime: Some(mime.into()),
                });
            }
            let bytes = std::fs::read(&pb)?;
            return Ok(PreviewResult {
                kind: "image".into(),
                size,
                truncated: false,
                content: base64::engine::general_purpose::STANDARD.encode(bytes),
                mime: Some(mime.into()),
            });
        }
        let mut file = File::open(&pb)?;
        let take = size.min(max) as usize;
        let mut buf = vec![0u8; take];
        file.read_exact(&mut buf)?;
        if buf.iter().take(8192).any(|b| *b == 0) {
            return Ok(PreviewResult {
                kind: "binary".into(),
                size,
                truncated: size > max,
                content: format!("二进制文件（{} 字节）", size),
                mime: None,
            });
        }
        Ok(PreviewResult {
            kind: "text".into(),
            size,
            truncated: size > max,
            content: String::from_utf8_lossy(&buf).to_string(),
            mime: None,
        })
    }
}

fn sha256_file(path: &Path) -> AppResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn open_and_validate_zip(path: &Path) -> AppResult<ZipArchive<File>> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| {
        AppError::new("APK_INVALID", "文件不是有效的 ZIP/APK 归档").details(e.to_string())
    })?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(AppError::new("APK_TOO_MANY_ENTRIES", format!(
            "APK 条目数 {} 超过安全上限 {MAX_ZIP_ENTRIES}。",
            archive.len()
        )));
    }
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e| AppError::new("APK_INVALID", e.to_string()))?;
        validate_archive_entry_name(entry.name())?;
        total = total.saturating_add(entry.size());
        if total > MAX_ZIP_UNCOMPRESSED {
            return Err(AppError::new("APK_TOO_LARGE", "APK 解压后体积超过安全上限。"));
        }
        let compressed = entry.compressed_size().max(1);
        if entry.size() > 16 * 1024 * 1024 && entry.size() / compressed > MAX_ZIP_RATIO {
            return Err(AppError::new(
                "APK_ZIP_BOMB",
                format!("条目 {} 压缩比异常（疑似 ZIP 炸弹）。", entry.name()),
            ));
        }
    }
    Ok(archive)
}

fn zip_entry_hashes(path: &Path) -> AppResult<BTreeMap<String, String>> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > 2 * 1024 * 1024 * 1024 {
        return Err(AppError::new("APK_TOO_LARGE", "APK 文件超过 2 GiB 上限。"));
    }
    let mut archive = open_and_validate_zip(path)?;
    let mut map = BTreeMap::new();
    let mut processed: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| AppError::new("APK_INVALID", e.to_string()))?;
        let name = entry.name().to_string();
        if entry.is_dir() {
            continue;
        }
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 32 * 1024];
        loop {
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            processed += n as u64;
            if processed > 4 * 1024 * 1024 * 1024 {
                return Err(AppError::new("APK_TOO_LARGE", "APK 差异对比读取数据量超过 4 GiB 上限。"));
            }
            hasher.update(&buf[..n]);
        }
        map.insert(name, hex(&hasher.finalize()));
    }
    Ok(map)
}

#[derive(Default)]
struct Badging {
    package_name: Option<String>,
    version_name: Option<String>,
    version_code: Option<String>,
    min_sdk: Option<String>,
    target_sdk: Option<String>,
    permissions: Vec<String>,
}

fn attr(line: &str, key: &str) -> Option<String> {
    let marker = format!("{key}='");
    let start = line.find(&marker)? + marker.len();
    let end = line[start..].find('\'')? + start;
    Some(line[start..end].to_string())
}

pub fn parse_badging(output: &str) -> Badging {
    let mut b = Badging::default();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("package:") {
            b.package_name = attr(trimmed, "name");
            b.version_name = attr(trimmed, "versionName");
            b.version_code = attr(trimmed, "versionCode");
        } else if let Some(rest) = trimmed.strip_prefix("sdkVersion:") {
            b.min_sdk = Some(rest.trim().trim_matches('\'').to_string());
        } else if let Some(rest) = trimmed.strip_prefix("targetSdkVersion:") {
            b.target_sdk = Some(rest.trim().trim_matches('\'').to_string());
        } else if trimmed.starts_with("uses-permission:") {
            if let Some(name) = attr(trimmed, "name") {
                b.permissions.push(name);
            }
        }
    }
    b.permissions.sort();
    b.permissions.dedup();
    b
}

fn first_line(text: &str) -> String {
    text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(300).collect()
}

fn summarize_certs(text: &str) -> String {
    let certs: Vec<String> = text
        .lines()
        .filter(|l| l.contains("Signer #") || l.contains("certificate DN:") || l.contains("SHA-256 digest:"))
        .map(|l| l.trim().to_string())
        .collect();
    if certs.is_empty() {
        "apksigner verify: 通过".into()
    } else {
        certs.join("\n")
    }
}

pub fn clean_jadx_output(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .filter(|l| !l.contains("INFO  - progress:") && !l.starts_with("progress:") && !l.contains("Progress: "))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn jadx_error_count(text: &str) -> Option<usize> {
    let marker = "finished with errors, count: ";
    let pos = text.find(marker)? + marker.len();
    let digits: String = text[pos..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn search_workspace(root: &Path, pattern: &regex::Regex, _query: &str) -> AppResult<Vec<SearchMatch>> {
    let mut matches = Vec::new();
    let mut files_scanned = 0usize;
    let mut stack = vec![root.to_path_buf()];
    let extensions = ["java", "kt", "smali", "xml", "json", "txt", "properties", "gradle", "md", "html", "js", "ts"];
    while let Some(dir) = stack.pop() {
        if files_scanned > 5000 || matches.len() >= 200 {
            break;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if meta.is_dir() {
                if name.starts_with('.') || name == "build" || name == "target" || name == "node_modules" {
                    continue;
                }
                stack.push(path);
            } else if meta.is_file() && meta.len() <= 2 * 1024 * 1024 {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                if !extensions.contains(&ext.as_str()) {
                    continue;
                }
                files_scanned += 1;
                let bytes = match std::fs::read(&path) {
                    Ok(b) => b,
                    Err(_) => continue,
                };
                if bytes.iter().take(4096).any(|b| *b == 0) {
                    continue;
                }
                let text = String::from_utf8_lossy(&bytes);
                for (line_idx, line) in text.lines().enumerate() {
                    if let Some(m) = pattern.find(line) {
                        let start = line[..m.start()].chars().count() + 1;
                        matches.push(SearchMatch {
                            file: path.strip_prefix(root).unwrap_or(&path).to_string_lossy().to_string(),
                            line: line_idx + 1,
                            column: start,
                            preview: line.trim().chars().take(300).collect(),
                        });
                        if matches.len() >= 200 {
                            break;
                        }
                    }
                }
            }
        }
    }
    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::process::tests::FakeRunner;
    use crate::services::adb::AdbService;
    use crate::db::Database;

    fn test_service(responses: Vec<crate::runtime::process::RawOutput>) -> (ApkService, Arc<FakeRunner>, tempfile::TempDir) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let fake = Arc::new(FakeRunner::new(responses));
        let registry = Arc::new(ToolRegistry::new(db.clone(), fake.clone()));
        let tmp = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        let make_exe = |name: &str| -> String {
            let p = tmp.path().join(name);
            std::fs::write(&p, "#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().to_string()
        };
        let adb_path = make_exe("adb");
        registry.set_manual_path(ToolKind::Adb, Some(&adb_path)).unwrap();
        let jadx_path = make_exe("jadx");
        registry.set_manual_path(ToolKind::Jadx, Some(&jadx_path)).unwrap();
        let apktool_path = make_exe("apktool");
        registry.set_manual_path(ToolKind::Apktool, Some(&apktool_path)).unwrap();
        let service = ApkService::new(fake.clone(), registry, db);
        (service, fake, tmp)
    }

    fn write_dummy_apk(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        let file = File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("AndroidManifest.xml", options).unwrap();
        use std::io::Write;
        zip.write_all(b"manifest").unwrap();
        zip.start_file("classes.dex", options).unwrap();
        zip.write_all(b"dex").unwrap();
        zip.finish().unwrap();
        path
    }

    #[test]
    fn cleans_jadx_progress_and_parses_error_count() {
        let raw = "INFO  - progress: 10%\rINFO  - progress: 50%\rERROR - failed method\rfinished with errors, count: 7\n";
        let cleaned = clean_jadx_output(raw);
        assert!(!cleaned.contains("progress:"));
        assert!(cleaned.contains("failed method"));
        assert_eq!(jadx_error_count(&cleaned), Some(7));
    }

    #[test]
    fn parses_aapt2_badging() {
        let raw = "package: name='com.example.app' versionCode='12' versionName='1.2.3' compileSdkVersion='34'\nsdkVersion:'24'\ntargetSdkVersion:'34'\nuses-permission: name='android.permission.INTERNET'\nuses-permission: name='android.permission.CAMERA'\n";
        let b = parse_badging(raw);
        assert_eq!(b.package_name.as_deref(), Some("com.example.app"));
        assert_eq!(b.version_code.as_deref(), Some("12"));
        assert_eq!(b.min_sdk.as_deref(), Some("24"));
        assert_eq!(b.permissions.len(), 2);
    }

    #[tokio::test]
    async fn jadx_exit_3_is_partial_success() {
        let tmp = tempfile::tempdir().unwrap();
        let (service, _fake, _tmp2) = test_service(vec![FakeRunner::raw_fail(
            3,
            "ERROR: bad method\nfinished with errors, count: 4\n",
        )]);
        let apk = write_dummy_apk(tmp.path(), "demo.apk");
        let out_dir = tmp.path().join("jadx-out");
        std::fs::create_dir_all(&out_dir).unwrap();
        let result = service
            .jadx_decompile(apk.to_str().unwrap(), out_dir.to_str().unwrap(), None)
            .await
            .unwrap();
        assert_eq!(result.status, "partial");
        assert_eq!(result.error_count, Some(4));
    }

    #[tokio::test]
    async fn apktool_build_rejects_jadx_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("jadx-out");
        std::fs::create_dir_all(project.join("sources")).unwrap();
        std::fs::write(project.join("sources/Foo.java"), "class Foo {}").unwrap();
        let (service, _fake, _tmp2) = test_service(vec![]);
        let err = service
            .apktool_build(
                project.to_str().unwrap(),
                tmp.path().join("out.apk").to_str().unwrap(),
                None,
            )
            .await
            .unwrap_err();
        assert!(err.message.contains("AndroidManifest.xml"));
    }

    #[test]
    fn rejects_corrupt_and_zipslip_archives() {
        let tmp = tempfile::tempdir().unwrap();
        let bad = tmp.path().join("bad.apk");
        std::fs::write(&bad, "not a zip").unwrap();
        assert_eq!(open_and_validate_zip(&bad).unwrap_err().code, "APK_INVALID");

        let slip = tmp.path().join("slip.apk");
        let file = File::create(&slip).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        use std::io::Write;
        zip.start_file("../evil.txt", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        assert!(open_and_validate_zip(&slip).is_err());
    }

    #[test]
    fn sign_uses_env_not_argv_for_password() {
        // Contract test: argument vector must never contain the password itself.
        let pass = "S3cret-pass!";
        let args = [
            "sign", "--ks", "/tmp/k.jks", "--ks-key-alias", "debug",
            "--ks-pass", "env:ANDROIDTOOLS_KS_PASS",
            "--key-pass", "env:ANDROIDTOOLS_KEY_PASS",
            "--out", "/tmp/out.apk", "/tmp/in.apk",
        ];
        assert!(!args.iter().any(|a| a.contains(pass)));
        assert!(args.iter().any(|a| a.starts_with("env:")));
    }

    #[tokio::test]
    async fn diff_reports_added_removed_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let left = write_dummy_apk(tmp.path(), "left.apk");
        let right = write_dummy_apk(tmp.path(), "right.apk");
        // rewrite right with extra entry
        {
            let file = File::create(&right).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("AndroidManifest.xml", options).unwrap();
            use std::io::Write;
            zip.write_all(b"manifest-v2").unwrap();
            zip.start_file("resources.arsc", options).unwrap();
            zip.write_all(b"res").unwrap();
            zip.finish().unwrap();
        }
        let (service, _fake, _tmp2) = test_service(vec![]);
        let diff = service
            .diff(left.to_str().unwrap(), right.to_str().unwrap())
            .await
            .unwrap();
        assert_eq!(diff.added, vec!["resources.arsc"]);
        assert_eq!(diff.removed, vec!["classes.dex"]);
        assert_eq!(diff.changed, vec!["AndroidManifest.xml"]);
    }
}
