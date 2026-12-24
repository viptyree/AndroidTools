use crate::db::Database;
use crate::domain::{FileItem, FileOpResult};
use crate::error::{AppError, AppResult};
use crate::security::{join_remote, normalize_remote_path, shell_quote, unique_child_path};
use crate::services::adb::AdbService;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

pub struct FilesService {
    adb: Arc<AdbService>,
    db: Arc<Database>,
}

impl FilesService {
    pub fn new(adb: Arc<AdbService>, db: Arc<Database>) -> Self {
        Self { adb, db }
    }

    pub fn list_local(path: &str) -> AppResult<Vec<FileItem>> {
        let dir = resolve_local_dir(path)?;
        let mut items = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.file_name().to_string_lossy().to_string();
            let full = entry.path();
            let meta = match std::fs::symlink_metadata(&full) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let is_symlink = meta.file_type().is_symlink();
            let is_directory = if is_symlink { false } else { meta.is_dir() };
            let modified_at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp(d.as_secs() as i64, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default()
                });
            items.push(FileItem {
                name,
                path: full.to_string_lossy().to_string(),
                is_directory,
                is_symlink,
                size: if is_directory { None } else { Some(meta.len()) },
                modified_at,
            });
        }
        items.sort_by(|a, b| {
            b.is_directory
                .cmp(&a.is_directory)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(items)
    }

    pub async fn list_remote(&self, serial: &str, path: &str) -> AppResult<Vec<FileItem>> {
        self.adb.list_remote(serial, path).await
    }

    pub async fn push(
        &self,
        serial: &str,
        local_paths: &[String],
        remote_dir: &str,
        conflict: &str,
        cancel: Option<crate::runtime::process::CancelFlag>,
    ) -> AppResult<Vec<FileOpResult>> {
        self.adb.push(serial, local_paths, remote_dir, conflict, cancel).await
    }

    pub async fn pull(
        &self,
        serial: &str,
        remote_paths: &[String],
        local_dir: &str,
        conflict: &str,
        cancel: Option<crate::runtime::process::CancelFlag>,
    ) -> AppResult<Vec<FileOpResult>> {
        self.adb.pull(serial, remote_paths, local_dir, conflict, cancel).await
    }

    pub fn mkdir_local(parent: &str, name: &str) -> AppResult<String> {
        let name = validate_local_name(name)?;
        let parent = resolve_local_dir(parent)?;
        let target = parent.join(name);
        if target.exists() {
            return Err(AppError::invalid_input("同名文件或文件夹已存在。"));
        }
        std::fs::create_dir(&target)?;
        Ok(target.to_string_lossy().to_string())
    }

    pub fn rename_local(path: &str, new_name: &str) -> AppResult<String> {
        let new_name = validate_local_name(new_name)?;
        let source = PathBuf::from(path);
        if !source.exists() {
            return Err(AppError::invalid_input("源路径不存在。"));
        }
        if is_protected_local(&source) {
            return Err(AppError::invalid_input("该路径受系统保护，禁止重命名。"));
        }
        let parent = source.parent().ok_or_else(|| AppError::invalid_input("无法重命名根目录。"))?;
        let target = parent.join(new_name);
        if target.exists() {
            return Err(AppError::invalid_input("目标名称已存在。"));
        }
        std::fs::rename(&source, &target)?;
        Ok(target.to_string_lossy().to_string())
    }

    pub fn delete_local(path: &str, confirmed: bool) -> AppResult<String> {
        if !confirmed {
            return Err(AppError::invalid_input("删除本地文件需要明确确认。"));
        }
        let target = PathBuf::from(path);
        if !target.exists() {
            return Err(AppError::invalid_input("目标不存在。"));
        }
        if is_protected_local(&target) {
            return Err(AppError::invalid_input("根目录、主目录或系统目录禁止删除。"));
        }
        // Prefer moving to trash so deletion is recoverable.
        let trash = trash_dir();
        if let Ok(trash) = trash {
            let dest = unique_child_path(&trash, &target.file_name().unwrap_or_default().to_string_lossy());
            if std::fs::rename(&target, &dest).is_ok() {
                return Ok(format!("已移至回收站：{}", dest.display()));
            }
        }
        if target.is_dir() {
            std::fs::remove_dir_all(&target)?;
        } else {
            std::fs::remove_file(&target)?;
        }
        Ok(format!("已删除：{}", target.display()))
    }

    pub async fn mkdir_remote(&self, serial: &str, parent: &str, name: &str) -> AppResult<String> {
        let name = validate_local_name(name)?;
        let parent = normalize_remote_path(parent, "/sdcard")?;
        let target = join_remote(&parent, &name);
        let command = format!("mkdir -p -- {}", shell_quote(&target));
        self.adb.shell_string(serial, &command, Some(20_000)).await?;
        Ok(target)
    }

    pub async fn rename_remote(&self, serial: &str, old_path: &str, new_name: &str) -> AppResult<String> {
        let new_name = validate_local_name(new_name)?;
        let old = normalize_remote_path(old_path, "/")?;
        let parent = old.rsplit_once('/').map(|(p, _)| if p.is_empty() { "/" } else { p }).unwrap_or("/");
        let target = join_remote(parent, &new_name);
        let command = format!("mv -- {} {}", shell_quote(&old), shell_quote(&target));
        self.adb.shell_string(serial, &command, Some(30_000)).await?;
        Ok(target)
    }

    pub async fn delete_remote(&self, serial: &str, paths: &[String], confirmed: bool) -> AppResult<Vec<FileOpResult>> {
        if !confirmed {
            return Err(AppError::invalid_input("删除远端文件不可恢复，需要明确确认。"));
        }
        if paths.is_empty() {
            return Err(AppError::invalid_input("请选择要删除的远端文件。"));
        }
        let mut results = Vec::new();
        for raw in paths {
            let normalized = match normalize_remote_path(raw, "/") {
                Ok(p) => p,
                Err(err) => {
                    results.push(FileOpResult { path: raw.clone(), ok: false, message: err.message, output_path: None });
                    continue;
                }
            };
            if is_protected_remote(&normalized) {
                results.push(FileOpResult {
                    path: normalized,
                    ok: false,
                    message: "受保护的远端系统或根目录禁止删除。".into(),
                    output_path: None,
                });
                continue;
            }
            let command = format!("rm -rf -- {}", shell_quote(&normalized));
            match self.adb.shell_string(serial, &command, Some(60_000)).await {
                Ok(out) => {
                    let ok = !out.to_lowercase().contains("permission denied") && !out.to_lowercase().contains("no such file");
                    results.push(FileOpResult {
                        path: normalized,
                        ok,
                        message: if ok {
                            if out.trim().is_empty() { "已删除".into() } else { out.trim().to_string() }
                        } else {
                            out.trim().to_string()
                        },
                        output_path: None,
                    });
                }
                Err(err) => results.push(FileOpResult {
                    path: normalized,
                    ok: false,
                    message: err.message,
                    output_path: None,
                }),
            }
        }
        Ok(results)
    }

    pub fn add_favorite(&self, device_serial: Option<&str>, path: &str, side: &str, label: &str) -> AppResult<()> {
        if path.trim().is_empty() {
            return Err(AppError::invalid_input("收藏路径不能为空。"));
        }
        if side != "local" && side != "remote" {
            return Err(AppError::invalid_input("收藏侧必须是 local 或 remote。"));
        }
        self.db.add_favorite(device_serial, path, side, label)
    }

    pub fn list_favorites(&self) -> AppResult<Vec<Value>> {
        self.db.list_favorites()
    }

    pub fn remove_favorite(&self, id: i64) -> AppResult<()> {
        self.db.remove_favorite(id)
    }
}

pub fn resolve_local_dir(path: &str) -> AppResult<PathBuf> {
    let trimmed = path.trim();
    let dir = if trimmed.is_empty() {
        home_dir().ok_or_else(|| AppError::new("NO_HOME", "无法确定用户主目录。"))?
    } else {
        PathBuf::from(trimmed)
    };
    if !dir.is_dir() {
        return Err(AppError::invalid_input(format!("本地目录不存在：{}", dir.display())));
    }
    Ok(dir)
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn trash_dir() -> AppResult<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = home_dir().ok_or_else(|| AppError::new("NO_HOME", "无法确定回收站目录。"))?;
        let trash = home.join(".Trash");
        std::fs::create_dir_all(&trash)?;
        Ok(trash)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let home = home_dir().ok_or_else(|| AppError::new("NO_HOME", "无法确定回收站目录。"))?;
        let trash = home.join(".local/share/Trash/files");
        std::fs::create_dir_all(&trash)?;
        Ok(trash)
    }
    #[cfg(not(unix))]
    {
        Err(AppError::new("NO_TRASH", "当前平台没有可用的回收站路径。"))
    }
}

pub fn validate_local_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err(AppError::invalid_input("名称不能为空或为 . / ..。"));
    }
    if trimmed.len() > 255
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(AppError::invalid_input("名称包含非法字符。"));
    }
    Ok(trimmed.to_string())
}

fn is_protected_local(path: &Path) -> bool {
    if path.parent().is_none() {
        return true; // filesystem root
    }
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches('/');
    if let Some(home) = home_dir() {
        if Path::new(trimmed) == home {
            return true;
        }
    }
    const PROTECTED: [&str; 9] = [
        "/System", "/usr", "/bin", "/sbin", "/etc", "/Applications", "/Library", "/private", "/opt",
    ];
    PROTECTED.iter().any(|p| trimmed == *p || trimmed.starts_with(&format!("{p}/")))
}

fn is_protected_remote(path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return true;
    }
    let segments: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if segments.is_empty() {
        return true;
    }
    const PROTECTED: [&str; 12] = [
        "/system", "/vendor", "/product", "/odm", "/data", "/proc", "/sys", "/dev", "/bin", "/sbin",
        "/sdcard/Android", "/storage/emulated/0/Android",
    ];
    if segments.len() == 1 && matches!(segments[0], "sdcard" | "storage" | "mnt" | "data" | "system") {
        return true;
    }
    PROTECTED.iter().any(|p| trimmed == *p || trimmed.starts_with(&format!("{p}/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_name_validation_blocks_traversal() {
        assert!(validate_local_name("../evil").is_err());
        assert!(validate_local_name("a/b").is_err());
        assert!(validate_local_name("normal 文件.txt").is_ok());
    }

    #[test]
    fn protected_paths_rejected() {
        assert!(is_protected_remote("/"));
        assert!(is_protected_remote("/system/app"));
        assert!(is_protected_remote("/sdcard/Android/data"));
        assert!(!is_protected_remote("/sdcard/Download/demo.txt"));
        assert!(is_protected_local(Path::new("/")));
        assert!(is_protected_local(Path::new("/usr/bin")));
    }

    #[test]
    fn delete_local_requires_confirmation() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let err = FilesService::delete_local(file.to_str().unwrap(), false).unwrap_err();
        assert!(err.message.contains("确认"));
        assert!(file.exists());
    }

    #[test]
    fn mkdir_local_creates_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let created = FilesService::mkdir_local(tmp.path().to_str().unwrap(), "新建文件夹").unwrap();
        assert!(Path::new(&created).is_dir());
        assert!(FilesService::mkdir_local(tmp.path().to_str().unwrap(), "新建文件夹").is_err());
    }
}
