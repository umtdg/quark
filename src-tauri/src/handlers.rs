use clap::Parser;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, Window, WindowEvent};
use tauri_plugin_global_shortcut::{Shortcut, ShortcutEvent, ShortcutState};

use crate::app::QuarkAppExt;
use crate::app::cli::{Cli, CommandContext};
use crate::app::config::AppConfig;
use crate::app::state::{AuthState, RuntimeState};
use crate::error::Result;

pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            log::debug!("Closing to system tray");

            window.hide_window().expect("failed to hide main window");
            api.prevent_close();
        }
        WindowEvent::Focused(false) if window.state::<AuthState>().is_logged_in().unwrap() => {
            log::debug!("Window lost focus, hiding");

            window.hide_window().expect("failed to hide main window");
        }
        _ => (),
    }
}

pub fn on_multiple_instance<R: Runtime>(app: &AppHandle<R>, args: Vec<String>, _cwd: String) {
    log::debug!("App re-launched with args {:?}", args);

    let args = Cli::parse_from(args);
    args.run(CommandContext::SingleInstance {
        app_handle: app.clone(),
    });
}

pub fn on_show_window<R, M>(app: &M) -> Result<()>
where
    R: Runtime,
    M: Manager<R> + Emitter<R>,
{
    if app.state::<RuntimeState>().stop_lock_timer()? {
        log::info!("Locking, as the window was hidden for the lock timeout");
        app.lock()?;
    }

    Ok(())
}

pub fn on_hide_window<R, M>(app: &M) -> Result<()>
where
    R: Runtime,
    M: Manager<R> + Emitter<R>,
{
    if !app.state::<AuthState>().is_unlocked()? {
        return Ok(());
    }

    let timeout = app.state::<AppConfig>().get_lock().timeout();
    if app
        .state::<RuntimeState>()
        .start_lock_timer(app.app_handle(), timeout)?
    {
        // restarts Proton's lock time along with quark's
        app.check_lock_in_background();
    }

    Ok(())
}

pub fn global_shortcut_handler<R: Runtime>(
    app: &AppHandle<R>,
    shortcut: &Shortcut,
    event: ShortcutEvent,
) {
    let app_config: State<'_, AppConfig> = app.state();
    if event.state() != ShortcutState::Pressed {
        return;
    }

    log::debug!("Detected global shortcut: '{}'", shortcut);
    if let Some(action) = app_config.get_global_shortcut_action(shortcut) {
        log::debug!("Action for shortcut is '{:?}'", action);
        match action {
            crate::app::config::GlobalShortcutAction::Show => {
                app.show_window().expect("failed to show main window");
            }
        }
    }
}
