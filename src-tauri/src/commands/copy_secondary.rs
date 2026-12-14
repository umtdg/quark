use tauri::{AppHandle, Runtime};

use super::copy_item::copy_item;
use crate::error::Result;
use crate::item::{CopyField, ItemRef};

#[tauri::command]
pub async fn copy_secondary<R: Runtime>(app: AppHandle<R>, item_ref: ItemRef) -> Result<bool> {
    copy_item(app, item_ref, CopyField::Secondary).await
}
