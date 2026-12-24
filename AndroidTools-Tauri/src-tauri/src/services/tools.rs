use crate::db::Database;
use crate::domain::ToolStatus;
use crate::error::{AppError, AppResult};
use crate::runtime::process::{RunOptions, Runner};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Adb,
    Jadx,
    Apktool,
    Apksigner,
    Zipalign,
    Aapt2,
    Java,
    Scrcpy,
    Ffmpeg,
    Ocr,
}

impl ToolKind {
    pub const ALL: [ToolKind; 10] = [
        ToolKind::Adb,
        ToolKind::Jadx,
        ToolKind::Apktool,
        ToolKind::Apksigner,
        ToolKind::Zipalign,
        ToolKind::Aapt2,
        ToolKind::Java,
        ToolKind::Scrcpy,
        ToolKind::Ffmpeg,
        ToolKind::Ocr,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ToolKind::Adb => "adb",
            ToolKind::Jadx => "jadx",
            ToolKind::Apktool => "apktool",
            ToolKind::Apksigner => "apksigner",
            ToolKind::Zipalign => "zipalign",
            ToolKind::Aapt2 => "aapt2",
            ToolKind::Java => "java",
            ToolKind::Scrcpy => "scrcpy",
            ToolKind::Ffmpeg => "ffmpeg",
            ToolKind::Ocr => "tesseract",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ToolKind::Adb => "Android Debug Bridge (adb)",
            ToolKind::Jadx => "jadx",
            ToolKind::Apktool => "apktool",
            ToolKind::Apksigner => "apksigner",
            ToolKind::Zipalign => "zipalign",
            ToolKind::Aapt2 => "aapt2",
            ToolKind::Java => "Java (JDK)",
            ToolKind::Scrcpy => "scrcpy",
            ToolKind::Ffmpeg => "FFmpeg",
            ToolKind::Ocr => "Tesseract OCR",
        }
    }

    pub fn from_id(id: &str) -> Option<ToolKind> {
        ToolKind::ALL.iter().copied().find(|k| k.id() == id)
    }

    pub fn version_args(self) -> Vec<String> {
        match self {
            ToolKind::Adb => vec!["version".into()],
            ToolKind::Jadx => vec!["--version".into()],
            ToolKind::Apktool => vec!["--version".into()],
            ToolKind::Apksigner => vec!["--version".into()],
            ToolKind::Zipalign => vec![],
            ToolKind::Aapt2 => vec!["version".into()],
            ToolKind::Java => vec!["-version".into()],
            ToolKind::Scrcpy => vec!["--version".into()],
            ToolKind::Ffmpeg => vec!["-version".into()],
            ToolKind::Ocr => vec!["--version".into()],
        }
    }

    pub fn install_source(self) -> &'static str {
        match std::env::consts::OS {
            "macos" => match self {
                ToolKind::Adb => "brew install --cask android-platform-tools",
                ToolKind::Jadx => "brew install jadx",
                ToolKind::Apktool => "brew install apktool",
                ToolKind::Apksigner | ToolKind::Zipalign | ToolKind::Aapt2 => "brew install --cask android-commandlinetools",
                ToolKind::Java => "brew install openjdk",
                ToolKind::Scrcpy => "brew install scrcpy",
                ToolKind::Ffmpeg => "brew install ffmpeg",
                ToolKind::Ocr => "brew install tesseract",
            },
            "windows" => match self {
                ToolKind::Adb => "winget install Google.PlatformTools",
                ToolKind::Jadx => "winget install skylot.jadx",
                ToolKind::Apktool => "winget install apktool",
                ToolKind::Java => "winget install EclipseAdoptium.Temurin.21.JDK",
                ToolKind::Scrcpy => "winget install Genymobile.scrcpy",
                ToolKind::Ffmpeg => "winget install Gyan.FFmpeg",
                _ => "手动安装并设置路径",
            },
            _ => match self {
                ToolKind::Adb => "sudo apt install android-tools-adb",
                ToolKind::Jadx => "sudo apt install jadx",
                ToolKind::Apktool => "sudo apt install apktool",
                ToolKind::Apksigner | ToolKind::Zipalign | ToolKind::Aapt2 => "sudo apt install aapt zipalign apksigner",
                ToolKind::Java => "sudo apt install openjdk-17-jdk-headless",
                ToolKind::Scrcpy => "sudo apt install scrcpy",
                ToolKind::Ffmpeg => "sudo apt install ffmpeg",
                ToolKind::Ocr => "sudo apt install tesseract-ocr",
            },
        }
    }
}

pub struct ToolRegistry {
    db: Arc<Database>,
    runner: Arc<dyn Runner>,
}

impl ToolRegistry {
    pub fn new(db: Arc<Database>, runner: Arc<dyn Runner>) -> Self {
        Self { db, runner }
    }

    fn setting_key(kind: ToolKind) -> String {
        format!("tool.path.{}", kind.id())
    }

    pub fn manual_path(&self, kind: ToolKind) -> Option<PathBuf> {
        self.db
            .get_setting(&Self::setting_key(kind))
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .map(PathBuf::from)
    }

    pub fn set_manual_path(&self, kind: ToolKind, path: Option<&str>) -> AppResult<()> {
        match path.map(|p| p.trim()).filter(|p| !p.is_empty()) {
            Some(p) => {
                let pb = PathBuf::from(p);
                if !pb.is_file() {
                    return Err(AppError::invalid_input(format!(
                        "所选路径不是可执行文件：{}",
                        pb.display()
                    )));
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::metadata(&pb)?.permissions().mode();
                    if mode & 0o111 == 0 {
                        return Err(AppError::invalid_input(format!(
                            "所选文件没有可执行权限：{}",
                            pb.display()
                        )));
                    }
                }
                self.db.set_setting(&Self::setting_key(kind), &serde_json::json!(pb.to_string_lossy()))?;
            }
            None => self.db.delete_setting(&Self::setting_key(kind))?,
        }
        Ok(())
    }

    pub fn candidate_dirs() -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(path) = std::env::var("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }
        let home = std::env::var("HOME").ok().map(PathBuf::from);
        if let Some(home) = &home {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join("Library/Android/sdk/platform-tools"));
            dirs.push(home.join("Library/Android/sdk/build-tools"));
            dirs.push(home.join("Library/Android/sdk/cmdline-tools/latest/bin"));
            dirs.push(home.join("Android/Sdk/platform-tools"));
            dirs.push(home.join("Android/Sdk/build-tools"));
            dirs.push(home.join(".jadx/bin"));
        }
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
        dirs
    }

    fn find_in_dirs(name: &str) -> Option<PathBuf> {
        let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
        for dir in Self::candidate_dirs() {
            let direct = dir.join(&exe);
            if direct.is_file() {
                return Some(direct);
            }
            // Versioned build-tools / Cellar layouts: scan one level under dir/name or dir itself.
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let candidate = p.join(&exe);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                    if p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("build-tools") || n.starts_with("jadx")).unwrap_or(false) {
                        if let Ok(inner) = std::fs::read_dir(&p) {
                            for inner_entry in inner.flatten() {
                                let c = inner_entry.path().join(&exe);
                                if c.is_file() {
                                    return Some(c);
                                }
                            }
                        }
                    }
                    let bin = p.join("bin").join(&exe);
                    if bin.is_file() {
                        return Some(bin);
                    }
                }
            }
        }
        None
    }

    pub fn resolve(&self, kind: ToolKind) -> Option<PathBuf> {
        if let Some(path) = self.manual_path(kind) {
            if path.is_file() {
                return Some(path);
            }
        }
        Self::find_in_dirs(kind.id())
    }

    pub fn require(&self, kind: ToolKind) -> AppResult<PathBuf> {
        self.resolve(kind)
            .ok_or_else(|| AppError::tool_missing(kind.display_name()))
    }

    pub async fn probe_version(&self, kind: ToolKind, path: &Path) -> (Option<String>, Option<String>) {
        let args = kind.version_args();
        if args.is_empty() {
            return (None, None);
        }
        match self
            .runner
            .run(path, &args, RunOptions::new().timeout_ms(8000).output_limit(64 * 1024))
            .await
        {
            Ok(out) => {
                let raw = if out.stdout.trim().is_empty() { out.stderr } else { out.stdout };
                let first = raw.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                if out.status == 0 || !first.is_empty() {
                    (Some(first.chars().take(160).collect()), None)
                } else {
                    (None, Some(format!("版本命令退出码 {}", out.status)))
                }
            }
            Err(err) => (None, Some(err.message)),
        }
    }

    pub async fn status(&self, kind: ToolKind) -> ToolStatus {
        let manual = self.manual_path(kind);
        let source = match &manual {
            Some(_) => Some("manual".to_string()),
            None => Some("auto".to_string()),
        };
        match self.resolve(kind) {
            Some(path) => {
                let (version, err) = self.probe_version(kind, &path).await;
                ToolStatus {
                    id: kind.id().to_string(),
                    installed: true,
                    executable_path: Some(path.to_string_lossy().to_string()),
                    version,
                    source,
                    issue: err,
                }
            }
            None => ToolStatus {
                id: kind.id().to_string(),
                installed: false,
                executable_path: None,
                version: None,
                source,
                issue: Some(format!("未找到 {}。可参考：{}", kind.display_name(), kind.install_source())),
            },
        }
    }

    pub async fn detect_all(&self) -> Vec<ToolStatus> {
        let mut out = Vec::new();
        for kind in ToolKind::ALL {
            out.push(self.status(kind).await);
        }
        out
    }

    /// Install a tool via the platform package manager. Never elevates privileges.
    pub async fn install(&self, kind: ToolKind) -> AppResult<String> {
        let program_and_args: Vec<String> = match std::env::consts::OS {
            "macos" => {
                let brew = Self::find_in_dirs("brew").unwrap_or_else(|| PathBuf::from("/opt/homebrew/bin/brew"));
                let args: Vec<String> = kind.install_source().split_whitespace().skip(1).map(|s| s.to_string()).collect();
                vec![brew.to_string_lossy().to_string()]
                    .into_iter()
                    .chain(args)
                    .collect()
            }
            "windows" => {
                let args: Vec<String> = kind
                    .install_source()
                    .split_whitespace()
                    .skip(1)
                    .map(|s| s.to_string())
                    .collect();
                let mut v = vec!["winget".to_string()];
                v.extend(args);
                v
            }
            _ => {
                return Err(AppError::new(
                    "INSTALL_REQUIRES_TERMINAL",
                    "Linux 安装需要管理员权限，请手动运行建议命令后重新检测。",
                )
                .details(kind.install_source())
                .hint("安装完成后点击刷新工具状态"));
            }
        };
        let program = PathBuf::from(&program_and_args[0]);
        let args = &program_and_args[1..];
        let output = self
            .runner
            .run(&program, args, RunOptions::new().timeout_ms(15 * 60 * 1000).output_limit(256 * 1024))
            .await?;
        let source = kind.install_source();
        if output.status != 0 {
            let _ = self.db.record_tool_install(kind.id(), None, source, "failed");
            return Err(AppError::command_failed("包管理器", output.status, &output.combined));
        }
        let status = self.status(kind).await;
        let _ = self.db.record_tool_install(kind.id(), status.version.as_deref(), source, "success");
        let text = if output.combined.trim().is_empty() {
            format!("{} 安装完成", kind.display_name())
        } else {
            output.combined
        };
        Ok(text)
    }

    pub fn environment_diagnostics(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        map.insert("os".into(), std::env::consts::OS.to_string());
        map.insert("arch".into(), std::env::consts::ARCH.to_string());
        map.insert("path".into(), std::env::var("PATH").unwrap_or_default());
        map.insert("adb_path".into(), self.resolve(ToolKind::Adb).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| "未找到".into()));
        map.insert("java_home".into(), std::env::var("JAVA_HOME").unwrap_or_else(|_| "未设置".into()));
        map.insert("android_home".into(), std::env::var("ANDROID_HOME").or_else(|_| std::env::var("ANDROID_SDK_ROOT")).unwrap_or_else(|_| "未设置".into()));
        map
    }
}
