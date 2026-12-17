use crate::error::Result;

#[tauri::command]
pub fn is_locked() -> Result<bool> {
    Ok(false)
}
