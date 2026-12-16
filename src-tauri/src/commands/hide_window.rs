use tauri::{AppHandle, Runtime};

use crate::app::QuarkAppExt;
use crate::error::Result;

#[tauri::command]
pub fn hide_window<R: Runtime>(app: AppHandle<R>) -> Result<()> {
    app.hide_window()
}
