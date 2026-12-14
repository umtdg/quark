pub mod cli;
pub mod config;
pub mod state;
pub mod tray;

#[cfg(target_os = "macos")]
pub mod panel;

use tauri::{App, Context, Emitter, Manager, RunEvent, Runtime, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;

use config::AppConfig;
use state::{AuthState, ItemState, RuntimeState};
use tray::create_icon;

use crate::error::{Error, Result};

pub trait QuarkAppExt<R: Runtime> {
    fn get_main_window(&self) -> Result<WebviewWindow<R>>;

    fn show_window(&self) -> Result<()>;

    fn hide_window(&self) -> Result<()>;

    fn lock(&self) -> Result<()>;

    fn logout(&self);

    fn remove_ended_session(&self);

    fn refresh_items(&self) -> impl Future<Output = Result<()>> + Send;

    fn refresh_items_in_background(&self);

    fn clear_clipboard(&self) -> Result<()>;
}

impl<R, T> QuarkAppExt<R> for T
where
    R: Runtime,
    T: Manager<R>,
    T: Emitter<R>,
{
    fn get_main_window(&self) -> Result<WebviewWindow<R>> {
        self.get_webview_window("main").ok_or(Error::Window(
            "Cannot find the main window. Try to kill any dangling processes".into(),
        ))
    }

    #[cfg(target_os = "macos")]
    fn show_window(&self) -> Result<()> {
        use tauri_nspanel::ManagerExt;

        log::info!("Showing and focusing main window");

        let panel = self
            .get_webview_panel("main")
            .map_err(|err| Error::Window(format!("{err:?}")))?;

        self.app_handle()
            .run_on_main_thread(move || panel.make_key_and_order_front())
            .map_err(|err| Error::Window(err.to_string()))
    }

    #[cfg(not(target_os = "macos"))]
    fn show_window(&self) -> Result<()> {
        log::info!("Showing and focusing main window");

        let window = self.get_main_window()?;

        window
            .show()
            .map_err(|err| Error::Window(err.to_string()))?;
        window
            .set_focus()
            .map_err(|err| Error::Window(err.to_string()))
    }

    #[cfg(target_os = "macos")]
    fn hide_window(&self) -> Result<()> {
        use tauri_nspanel::ManagerExt;

        log::info!("Hiding window");

        let panel = self
            .get_webview_panel("main")
            .map_err(|err| Error::Window(format!("{err:?}")))?;

        self.app_handle()
            .run_on_main_thread(move || panel.hide())
            .map_err(|err| Error::Window(err.to_string()))
    }

    #[cfg(not(target_os = "macos"))]
    fn hide_window(&self) -> Result<()> {
        log::info!("Hiding window");

        let window = self.get_main_window()?;

        window.hide().map_err(|err| Error::Window(err.to_string()))
    }

    fn lock(&self) -> Result<()> {
        log::warn!("Locking is not implemented yet");

        Ok(())
    }

    fn logout(&self) {
        let app = self.app_handle().clone();

        tauri::async_runtime::spawn(async move {
            if let Err(err) = app.state::<AuthState>().logout().await {
                log::error!("Failed to log out: {err}");
            }

            if let Err(err) = app.state::<ItemState>().clear() {
                log::error!("Failed to clear the items: {err}");
            }

            if let Err(err) = app.emit("state-changed", None::<&str>) {
                log::error!("Failed to notify the window about the logout: {err}");
            }
        });
    }

    fn remove_ended_session(&self) {
        let app = self.app_handle().clone();

        tauri::async_runtime::spawn(async move {
            match app.state::<AuthState>().remove_ended_session().await {
                Ok(false) => return,
                Ok(true) => {}
                Err(err) => log::error!("Failed to remove the session that Proton ended: {err}"),
            }

            if let Err(err) = app.state::<ItemState>().clear() {
                log::error!("Failed to clear the items: {err}");
            }

            if let Err(err) = app.emit("state-changed", None::<&str>) {
                log::error!("Failed to notify the window about the ended session: {err}");
            }
        });
    }

    fn refresh_items(&self) -> impl Future<Output = Result<()>> + Send {
        // owned by the future, so that the future doesn't borrow `self`
        let app = self.app_handle().clone();

        async move {
            let pass_client = app.state::<AuthState>().pass_client()?;
            app.state::<ItemState>().refresh(&pass_client).await?;
            app.emit("items-changed", None::<&str>)?;

            Ok(())
        }
    }

    fn refresh_items_in_background(&self) {
        let app = self.app_handle().clone();

        tauri::async_runtime::spawn(async move {
            let Err(err) = app.refresh_items().await else {
                return;
            };

            log::error!("Failed to load the items: {err}");
            if let Err(err) = app.emit("items-refresh-failed", err.to_string()) {
                log::error!("Failed to notify the window about the failed refresh: {err}");
            }
        });
    }

    fn clear_clipboard(&self) -> Result<()> {
        log::debug!("Clearing clipboard");

        self.clipboard().clear()?;
        self.emit("clipboard-clear", None::<&str>)?;

        Ok(())
    }
}

pub fn launch_app<R: Runtime>(
    app: App<R>,
    app_config: AppConfig,
    runtime_state: RuntimeState,
) -> Result<()> {
    log::info!("Launching application with config: {:?}", app_config);

    let _tray_icon = create_icon(app.handle())?;

    // managed before restoring, as Proton can report the restored session as ended right away
    app.manage(ItemState::new());
    app.manage(AuthState::new(app.handle(), runtime_state.data_dir.clone()));
    if let Err(err) = tauri::async_runtime::block_on(app.state::<AuthState>().restore()) {
        log::error!("Could not open the local session storage: {err}");
    }

    app.manage(app_config);
    app.manage(runtime_state);

    if matches!(app.state::<AuthState>().is_logged_in(), Ok(true)) {
        app.refresh_items_in_background();
    }

    log::info!("Runing application");
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Err(err) = tauri::async_runtime::block_on(app.state::<AuthState>().flush())
        {
            log::error!("Failed to save the session: {err}");
        }
    });

    Ok(())
}

pub trait QuarkAppContextExt<R: Runtime> {
    fn print_version(&self);

    fn print_info(&self);
}

impl<R> QuarkAppContextExt<R> for Context<R>
where
    R: Runtime,
{
    fn print_version(&self) {
        println!("{}", self.package_info().version);
    }

    fn print_info(&self) {
        let package_info = self.package_info();
        println!("{} {}", package_info.name, package_info.version);
        println!("Authors: {}", package_info.authors);
        println!("Description: {}", package_info.description);
    }
}
