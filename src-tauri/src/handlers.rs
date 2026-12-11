use clap::Parser;
use tauri::{AppHandle, Manager, Runtime, State, Window, WindowEvent};
use tauri_plugin_global_shortcut::{Shortcut, ShortcutEvent, ShortcutState};

use crate::app::cli::{Cli, CommandContext};
use crate::app::config::AppConfig;
use crate::app::state::AuthState;
use crate::app::QuarkAppExt;

pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            log::debug!("Closing to system tray");

            window.hide().unwrap();
            api.prevent_close();
        }
        WindowEvent::Focused(false) if is_logged_in(window) => {
            log::debug!("Window lost focus, hiding");

            window.hide().unwrap();
        }
        _ => (),
    }
}

fn is_logged_in<R: Runtime>(window: &Window<R>) -> bool {
    let Some(auth_state) = window.try_state::<AuthState>() else {
        return false;
    };

    auth_state.is_logged_in().unwrap_or_else(|err| {
        log::error!("Could not check whether logged in: {err}");
        false
    })
}

pub fn on_multiple_instance<R: Runtime>(app: &AppHandle<R>, args: Vec<String>, _cwd: String) {
    log::debug!("App re-launched with args {:?}", args);

    let args = Cli::parse_from(args);
    args.run(CommandContext::SingleInstance {
        app_handle: app.clone(),
    });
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
