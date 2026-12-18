use tauri::{AppHandle, Runtime};

use crate::app::QuarkAppExt;

#[tauri::command]
pub fn logout<R: Runtime>(app: AppHandle<R>) {
    app.logout();
}
