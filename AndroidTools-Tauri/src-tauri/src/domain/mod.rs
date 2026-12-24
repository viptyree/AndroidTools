use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub serial: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport_id: Option<String>,
    pub state: String,
    pub last_seen: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_raw: Option<String>,
}

impl Device {
    pub fn is_connected(&self) -> bool {
        self.state == "device"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub id: String,
    pub installed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executable_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileItem {
    pub name: String,
    pub path: String,
    pub is_directory: bool,
    pub is_symlink: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOpResult {
    pub path: String,
    pub ok: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_serial: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AppError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskEvent {
    pub id: i64,
    pub task_id: String,
    pub seq: i64,
    pub level: String,
    pub message: String,
    pub occurred_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageInfo {
    pub package_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub is_system: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apk_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub serial: String,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub android_version: Option<String>,
    pub sdk: Option<String>,
    pub abis: Option<String>,
    pub battery_level: Option<String>,
    pub battery_status: Option<String>,
    pub memory_total: Option<String>,
    pub storage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApkInspect {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub entry_count: usize,
    pub dex_count: usize,
    pub has_manifest: bool,
    pub package_name: Option<String>,
    pub version_name: Option<String>,
    pub version_code: Option<String>,
    pub min_sdk: Option<String>,
    pub target_sdk: Option<String>,
    pub permissions: Vec<String>,
    pub certs_summary: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workflow {
    pub id: String,
    pub schema_version: i64,
    pub version: i64,
    pub name: String,
    pub nodes: Vec<Value>,
    pub edges: Vec<Value>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRun {
    pub id: String,
    pub workflow_id: String,
    pub version: i64,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRun {
    pub run_id: String,
    pub node_id: String,
    pub attempt: i64,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AppError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
}

pub fn resolve_device<'a>(
    devices: &'a [Device],
    selected_serial: Option<&str>,
) -> AppResult<&'a Device> {
    let connected: Vec<&Device> = devices.iter().filter(|d| d.is_connected()).collect();
    if let Some(serial) = selected_serial {
        if let Some(found) = connected.iter().find(|d| d.serial == serial) {
            return Ok(*found);
        }
    }
    if connected.len() == 1 {
        return Ok(connected[0]);
    }
    if connected.is_empty() {
        return Err(AppError::no_device());
    }
    Err(AppError::multiple_devices())
}

/// Parse `adb devices -l` output. Tolerates daemon startup lines, blank lines and
/// new adb states such as `no permissions` and `authorizing`.
pub fn parse_adb_devices(output: &str, now: &str) -> Vec<Device> {
    let mut devices = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("List of devices")
            || line.starts_with('*')
            || line.starts_with("adb server")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else { continue };
        let Some(state_token) = parts.next() else { continue };
        // Handle "no permissions" pseudo state.
        let mut state_raw = state_token.to_string();
        let mut rest: Vec<&str> = parts.collect();
        if state_token == "no" && rest.first().map(|s| *s) == Some("permissions") {
            state_raw = "no permissions".to_string();
            if !rest.is_empty() {
                rest.remove(0);
            }
        }
        let state = match state_token {
            "device" => "device",
            "offline" => "offline",
            "unauthorized" => "unauthorized",
            "recovery" | "sideload" | "bootloader" | "authorizing" | "connecting" => "offline",
            _ => "unknown",
        };
        let mut model = None;
        let mut product = None;
        let mut transport_id = None;
        for token in rest {
            if let Some((key, value)) = token.split_once(':') {
                match key {
                    "model" => model = Some(value.replace('_', " ")),
                    "product" => product = Some(value.to_string()),
                    "transport_id" => transport_id = Some(value.to_string()),
                    _ => {}
                }
            }
        }
        devices.push(Device {
            serial: serial.to_string(),
            model,
            product,
            transport_id,
            state: state.to_string(),
            last_seen: now.to_string(),
            state_raw: Some(state_raw),
        });
    }
    devices
}

/// Parse `ls -1Ap` output into remote entries. Handles CRLF, ANSI noise and
/// arbitrary Unicode names; names ending with `/` are directories.
pub fn parse_remote_entries(output: &str, base_path: &str) -> Vec<FileItem> {
    let base = base_path.trim_end_matches('/');
    let mut entries: Vec<FileItem> = output
        .lines()
        .map(|line| line.trim_end_matches('\r').trim_end_matches("\u{1b}[0m"))
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .map(|raw| {
            let is_directory = raw.ends_with('/');
            let name = raw.trim_end_matches('/').to_string();
            let path = if base.is_empty() {
                format!("/{name}")
            } else {
                format!("{base}/{name}")
            };
            FileItem {
                name,
                path,
                is_directory,
                is_symlink: false,
                size: None,
                modified_at: None,
            }
        })
        .collect();
    entries.sort_by(|a, b| {
        b.is_directory
            .cmp(&a.is_directory)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(serial: &str, state: &str) -> Device {
        Device {
            serial: serial.into(),
            model: None,
            product: None,
            transport_id: None,
            state: state.into(),
            last_seen: "2026-01-01T00:00:00Z".into(),
            state_raw: None,
        }
    }

    #[test]
    fn empty_devices_return_no_device() {
        assert_eq!(resolve_device(&[], None).unwrap_err().code, "NO_DEVICE");
    }

    #[test]
    fn resolves_single_device_automatically() {
        let devices = vec![device("A", "device")];
        assert_eq!(resolve_device(&devices, None).unwrap().serial, "A");
    }

    #[test]
    fn refuses_multiple_unselected_devices() {
        let devices = vec![device("A", "device"), device("B", "device")];
        assert_eq!(resolve_device(&devices, None).unwrap_err().code, "MULTIPLE_DEVICES");
        assert_eq!(resolve_device(&devices, Some("B")).unwrap().serial, "B");
    }

    #[test]
    fn ignores_offline_when_selecting() {
        let devices = vec![device("A", "offline"), device("B", "device")];
        assert_eq!(resolve_device(&devices, Some("A")).unwrap().serial, "B");
    }

    #[test]
    fn parses_daemon_lines_and_metadata() {
        let out = "* daemon not running; starting now at tcp:5037\n* daemon started successfully\nList of devices attached\nemulator-5554\tdevice product:sdk_gphone model:Pixel_7 transport_id:1\nR58N123\tunauthorized usb:1-1\n";
        let devices = parse_adb_devices(out, "now");
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].model.as_deref(), Some("Pixel 7"));
        assert_eq!(devices[0].transport_id.as_deref(), Some("1"));
        assert_eq!(devices[1].state, "unauthorized");
    }

    #[test]
    fn parses_remote_entries_with_unicode_and_sorting() {
        let out = "照片/\nreadme.txt\r\n子目录/\n";
        let entries = parse_remote_entries(out, "/sdcard/");
        let photo = entries.iter().find(|e| e.name == "照片").unwrap();
        assert!(photo.is_directory);
        assert_eq!(photo.path, "/sdcard/照片");
        assert_eq!(entries.last().unwrap().name, "readme.txt");
    }
}
