use tauri::{AppHandle, Emitter, Runtime, State};
use zeroize::Zeroizing;

use crate::app::QuarkAppExt;
use crate::app::config::AppConfig;
use crate::app::state::AuthState;
use crate::error::{Error, Result};
use crate::proton::lock::validate_pin;

#[tauri::command]
pub async fn unlock<R: Runtime>(
    app: AppHandle<R>,
    config: State<'_, AppConfig>,
    auth_state: State<'_, AuthState>,
    pin: String,
) -> Result<()> {
    let pin = Zeroizing::new(pin);
    validate_pin(&pin)?;

    let lock_timeout = config.get_lock().timeout();
    let result = auth_state.unlock(&pin, lock_timeout).await;

    match &result {
        Ok(()) if auth_state.is_unlocked()? => {
            tauri::async_runtime::spawn(app.refresh_items());
        }
        Err(err @ (Error::TooManyPinAttempts | Error::SessionEnded)) => {
            app.emit("signed-out", err.to_string())?;
        }
        _ => {}
    }

    app.emit("state-changed", None::<&str>)?;

    result
}
