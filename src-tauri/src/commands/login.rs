use tauri::{AppHandle, Emitter, Runtime, State};

use crate::app::QuarkAppExt;
use crate::app::state::AuthState;
use crate::error::Result;

#[tauri::command]
pub async fn login<R: Runtime>(app: AppHandle<R>, auth_state: State<'_, AuthState>) -> Result<()> {
    let result = auth_state.login().await;

    // grab focus from the browser
    if let Err(err) = app.show_window() {
        log::warn!("Could not show the window after the login: {err}");
    }
    app.emit("state-changed", None::<&str>)?;

    result
}
