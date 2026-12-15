use tauri::State;

use crate::app::state::AuthState;
use crate::error::Result;

#[tauri::command]
pub fn submit_extra_password(auth_state: State<'_, AuthState>, password: String) -> Result<()> {
    auth_state.submit_extra_password(password)
}
