use crate::error::{Error, Result};

#[tauri::command]
pub async fn refresh_items() -> Result<()> {
    Err(Error::NotAvailable("Refreshing items"))
}
