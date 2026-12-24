pub mod apk;
pub mod apps;
pub mod devices;
pub mod files;
pub mod media;
pub mod settings;
pub mod system;
pub mod tasks;
pub mod terminal;
pub mod workflow;

use crate::context::AppContext;
use crate::error::{AppError, AppResult};
use crate::security::validate_serial;
use std::sync::Arc;

pub async fn resolve_serial(ctx: &Arc<AppContext>, serial: Option<String>) -> AppResult<String> {
    if let Some(s) = serial.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return validate_serial(s);
    }
    let saved = ctx
        .db
        .get_setting("ui.selectedDevice")?
        .and_then(|v| v.as_str().map(|s| s.to_string()));
    let devices = ctx.adb.list_devices().await?;
    let device = crate::domain::resolve_device(&devices, saved.as_deref())?;
    validate_serial(&device.serial)
}
