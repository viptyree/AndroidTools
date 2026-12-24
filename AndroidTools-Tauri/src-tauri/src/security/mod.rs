use crate::error::{AppError, AppResult};
use std::path::{Component, Path, PathBuf};

/// Validate an ADB device serial. Serials are passed as an argument (never through
/// a shell), but still reject whitespace, control characters and option-like
/// values to prevent accidental flag injection into adb.
pub fn validate_serial(serial: &str) -> AppResult<String> {
    let trimmed = serial.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(AppError::invalid_input("设备序列号无效。"));
    }
    if trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
    {
        return Err(AppError::invalid_input("设备序列号包含非法字符。"));
    }
    Ok(trimmed.to_string())
}

/// Validate `host:port` wireless debug address.
pub fn validate_address(address: &str, label: &str) -> AppResult<String> {
    let trimmed = address.trim();
    let (host, port) = trimmed
        .rsplit_once(':')
        .ok_or_else(|| AppError::invalid_input(format!("{label}必须包含端口，例如 192.168.1.20:37123。")))?;
    if host.is_empty() || host.len() > 255 {
        return Err(AppError::invalid_input(format!("{label}主机无效。")));
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':'))
    {
        return Err(AppError::invalid_input(format!("{label}主机包含非法字符。")));
    }
    let port_num: u16 = port
        .parse()
        .map_err(|_| AppError::invalid_input(format!("{label}端口无效。")))?;
    if port_num == 0 {
        return Err(AppError::invalid_input(format!("{label}端口必须大于 0。")));
    }
    Ok(format!("{host}:{port_num}"))
}

pub fn validate_pairing_code(code: &str) -> AppResult<String> {
    let trimmed = code.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::invalid_input("请输入有效的无线调试配对码。"));
    }
    if !trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AppError::invalid_input("配对码只能包含字母和数字。"));
    }
    Ok(trimmed.to_string())
}

pub fn validate_package(package: &str) -> AppResult<String> {
    let trimmed = package.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= 255
        && trimmed.split('.').count() >= 2
        && trimmed.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic() || c == '_')
                    .unwrap_or(false)
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
    if !valid {
        return Err(AppError::invalid_input("包名格式无效，例如 com.example.app。"));
    }
    Ok(trimmed.to_string())
}

/// Normalize an Android remote path. Rejects NUL/newline and traversal segments.
pub fn normalize_remote_path(path: &str, default_path: &str) -> AppResult<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Ok(default_path.to_string());
    }
    if trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(AppError::invalid_input("远程路径包含非法控制字符。"));
    }
    if !trimmed.starts_with('/') {
        return Err(AppError::invalid_input("远程路径必须是以 / 开头的绝对路径。"));
    }
    if trimmed.len() > 4096 {
        return Err(AppError::invalid_input("远程路径过长。"));
    }
    for segment in trimmed.split('/') {
        if segment == ".." {
            return Err(AppError::invalid_input("远程路径不允许包含 .. 片段。"));
        }
    }
    let cleaned = collapse_slashes(trimmed);
    Ok(if cleaned.is_empty() { "/".to_string() } else { cleaned })
}

fn collapse_slashes(path: &str) -> String {
    let mut result = String::new();
    let mut prev_slash = false;
    for ch in path.chars() {
        if ch == '/' {
            if !prev_slash {
                result.push(ch);
            }
            prev_slash = true;
        } else {
            prev_slash = false;
            result.push(ch);
        }
    }
    result
}

/// POSIX single-quote for Android's sh. The result is passed as a single argv
/// element to `adb shell`, which joins argv with spaces before handing to sh.
pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn join_remote(base: &str, name: &str) -> String {
    if base.ends_with('/') {
        format!("{base}{name}")
    } else {
        format!("{base}/{name}")
    }
}

/// Reject path traversal / absolute paths inside archives.
pub fn validate_archive_entry_name(name: &str) -> AppResult<()> {
    if name.is_empty() || name.contains('\0') {
        return Err(AppError::invalid_input("压缩包包含非法文件名。"));
    }
    let normalized = name.replace('\\', "/");
    let path = Path::new(&normalized);
    if path.is_absolute() {
        return Err(AppError::invalid_input(format!("压缩包包含绝对路径：{name}")));
    }
    for component in path.components() {
        if matches!(component, Component::ParentDir | Component::Prefix(_) | Component::RootDir) {
            return Err(AppError::invalid_input(format!("压缩包包含路径穿越：{name}")));
        }
    }
    Ok(())
}

/// Resolve a path relative to a workspace root and ensure the result stays inside.
pub fn safe_join(root: &Path, relative: &str) -> AppResult<PathBuf> {
    validate_archive_entry_name(relative)?;
    let candidate = root.join(relative);
    if candidate.starts_with(root) {
        Ok(candidate)
    } else {
        Err(AppError::invalid_input("路径越出允许的工作区。"))
    }
}

/// Redact secrets from log/error text.
pub fn redact(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        if secret.len() >= 3 {
            out = out.replace(secret, "[REDACTED]");
        }
    }
    out
}

/// Generate a collision-free child path inside `dir` for `name`.
pub fn unique_child_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .to_string();
    let ext = path.extension().and_then(|s| s.to_str()).map(|s| s.to_string());
    for index in 1..10_000 {
        let file_name = match &ext {
            Some(ext) => format!("{stem} ({index}).{ext}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = dir.join(&file_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}", uuid::Uuid::new_v4()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_rejects_flag_injection() {
        assert!(validate_serial("-s").is_err());
        assert!(validate_serial("A B").is_err());
        assert_eq!(validate_serial("192.168.1.5:5555").unwrap(), "192.168.1.5:5555");
    }

    #[test]
    fn address_requires_valid_port() {
        assert!(validate_address("192.168.1.5", "地址").is_err());
        assert!(validate_address("192.168.1.5:0", "地址").is_err());
        assert!(validate_address("192.168.1.5:99999", "地址").is_err());
        assert_eq!(validate_address("10.0.0.2:37123", "地址").unwrap(), "10.0.0.2:37123");
    }

    #[test]
    fn remote_path_rejects_traversal_and_quotes() {
        assert!(normalize_remote_path("/sdcard/../etc", "/sdcard").is_err());
        assert!(normalize_remote_path("relative", "/sdcard").is_err());
        assert!(normalize_remote_path("/sdcard/\nrm -rf", "/sdcard").is_err());
        assert!(normalize_remote_path("/sdcard/a b", "/sdcard").is_ok());
    }

    #[test]
    fn shell_quote_handles_single_quotes() {
        assert_eq!(shell_quote("/sdcard/a'b c"), "'/sdcard/a'\\''b c'");
    }

    #[test]
    fn archive_entry_validation_blocks_zip_slip() {
        assert!(validate_archive_entry_name("../../etc/passwd").is_err());
        assert!(validate_archive_entry_name("/etc/passwd").is_err());
        assert!(validate_archive_entry_name("classes.dex").is_ok());
    }

    #[test]
    fn package_validation() {
        assert!(validate_package("com.example.app").is_ok());
        assert!(validate_package("com.example; rm -rf /").is_err());
        assert!(validate_package("single").is_err());
    }

    #[test]
    fn redaction_removes_secret() {
        let out = redact("pair failed for 123456", &["123456"]);
        assert!(!out.contains("123456"));
        assert!(out.contains("[REDACTED]"));
    }
}
