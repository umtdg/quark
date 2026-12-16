use tauri::State;

use crate::app::state::{AccessState, AuthState};
use crate::error::Result;

#[tauri::command]
pub fn get_access_state(auth_state: State<'_, AuthState>) -> Result<AccessState> {
    auth_state.access_state()
}
