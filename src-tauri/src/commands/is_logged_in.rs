use tauri::State;

use crate::app::state::AuthState;
use crate::error::Result;

#[tauri::command]
pub fn is_logged_in(auth_state: State<'_, AuthState>) -> Result<bool> {
    auth_state.is_logged_in()
}
