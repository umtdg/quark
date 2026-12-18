use tauri::{AppHandle, Runtime};

use crate::app::QuarkAppExt;
use crate::error::{Error, Result};

#[tauri::command]
pub async fn lock<R: Runtime>(app_handle: AppHandle<R>) -> Result<()> {
    app_handle.lock().map_err(|err| {
        log::error!("Failed to lock: {err}");
        Error::LockFailed
    })
}
