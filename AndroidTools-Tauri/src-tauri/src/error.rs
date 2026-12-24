use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            details: None,
            retryable: false,
            action_hint: None,
            task_id: None,
        }
    }

    pub fn details(mut self, details: impl Into<String>) -> Self {
        let text = details.into();
        if !text.trim().is_empty() {
            self.details = Some(text);
        }
        self
    }

    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.action_hint = Some(hint.into());
        self
    }

    pub fn task(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new("INVALID_INPUT", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("NOT_FOUND", message)
    }

    pub fn tool_missing(name: &str) -> Self {
        Self::new("TOOL_MISSING", format!("未找到 {name}。请在 Settings 中安装或设置工具路径。"))
            .hint("打开 Settings 检查工具状态或设置可执行文件路径")
    }

    pub fn no_device() -> Self {
        Self::new("NO_DEVICE", "没有可用的在线 ADB 设备。请先连接或配对设备。")
            .hint("连接 USB 并开启 USB 调试，或在 Devices 页面无线连接")
    }

    pub fn multiple_devices() -> Self {
        Self::new("MULTIPLE_DEVICES", "检测到多个在线设备，请先明确选择目标设备。")
            .hint("在顶部设备选择器中选择目标设备")
    }

    pub fn command_failed(tool: &str, status: i32, output: &str) -> Self {
        let detail = output.trim();
        Self::new(
            "COMMAND_FAILED",
            format!("{tool} 执行失败（退出码 {status}）"),
        )
        .details(if detail.is_empty() { "无输出".to_string() } else { detail.to_string() })
    }

    pub fn cancelled() -> Self {
        Self::new("CANCELLED", "任务已取消")
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::new("IO_ERROR", value.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(value: rusqlite::Error) -> Self {
        Self::new("DATABASE_ERROR", value.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::new("SERIALIZE_ERROR", value.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
