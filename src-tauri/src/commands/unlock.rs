use crate::error::Result;

#[tauri::command]
pub async fn unlock() -> Result<()> {
    log::warn!("Unlocking is not implemented yet");

    Ok(())
}
