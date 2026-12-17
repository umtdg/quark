use tauri::{AppHandle, Runtime};

use crate::app::QuarkAppExt;
use crate::error::Result;

#[tauri::command]
pub async fn refresh_items<R: Runtime>(app: AppHandle<R>) -> Result<()> {
    app.try_refresh_items().await
}
