use tauri::State;

use crate::app::state::AuthState;
use crate::error::Result;

#[tauri::command]
pub fn cancel_login(auth_state: State<'_, AuthState>) -> Result<()> {
    auth_state.cancel_login()
}
