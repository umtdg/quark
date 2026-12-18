// required by the futures of the Proton crates, same as in pass-cli
#![recursion_limit = "256"]

pub mod app;
pub mod commands;
pub mod constants;
pub mod error;
pub mod handlers;
pub mod item;
pub mod proton;
pub mod serde;

use clap::Parser;
use log::LevelFilter;
use tauri::plugin::TauriPlugin;
use tauri::{App, Builder, Context, Runtime, Wry};

use crate::app::cli::{Cli, CommandContext};
use crate::app::config::AppConfig;
use crate::app::state::RuntimeState;
use crate::commands::{
    cancel_login, copy_alt, copy_primary, copy_secondary, create_pin, get_access_state, get_items,
    get_shortcut_action, hide_window, lock, login, logout, refresh_items, submit_extra_password,
    unlock,
};
use crate::error::Result;
use crate::handlers::{global_shortcut_handler, on_multiple_instance, on_window_event};

fn build_log<R: Runtime>(app_config: &AppConfig) -> TauriPlugin<R> {
    tauri_plugin_log::Builder::new()
        .targets([tauri_plugin_log::Target::new(
            tauri_plugin_log::TargetKind::LogDir { file_name: None },
        )])
        .max_file_size(50 * 1024)
        .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(2))
        .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
        .level(app_config.get_level_filter())
        .level_for("muon", LevelFilter::Off)
        .build()
}

fn build_global_shortcut<R: Runtime>(app_config: &AppConfig) -> Result<TauriPlugin<R>> {
    Ok(tauri_plugin_global_shortcut::Builder::new()
        .with_shortcuts(app_config.get_global_shortcuts())?
        .with_handler(global_shortcut_handler)
        .build())
}

fn build_app<R: Runtime>(context: Context<R>, app_config: &AppConfig) -> Result<App<R>> {
    let builder = Builder::<R>::new()
        .plugin(build_log(app_config))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_single_instance::init(on_multiple_instance))
        .plugin(build_global_shortcut(app_config)?);

    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init()).setup(|app| {
        use tauri_nspanel::{CollectionBehavior, PanelLevel, StyleMask, WebviewWindowExt};

        use crate::{app::QuarkAppExt, error::Error};

        log::info!("Converting main window to NSPanel");

        let window = app.get_main_window()?;

        let panel = window
            .to_panel::<app::panel::MainPanel<R>>()
            .map_err(|err| Error::Window(err.to_string()))?;

        panel.set_style_mask(StyleMask::empty().nonactivating_panel().into());
        panel.set_level(PanelLevel::PopUpMenu.value());
        panel.set_collection_behavior(
            CollectionBehavior::new()
                .full_screen_auxiliary()
                .can_join_all_spaces()
                .into(),
        );

        Ok(())
    });

    builder
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            copy_primary,
            copy_secondary,
            copy_alt,
            refresh_items,
            get_items,
            login,
            cancel_login,
            submit_extra_password,
            logout,
            create_pin,
            lock,
            unlock,
            get_access_state,
            get_shortcut_action,
            hide_window,
        ])
        .build(context)
        .map_err(Into::into)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> Result<()> {
    let cli = Cli::parse();

    let context = tauri::generate_context!();

    // run if the command is instance independent before doing anything
    // and exit since the command doesn't require launching or
    // handling by single instance plugin
    if cli.run_instance_independent(&context) {
        return Ok(());
    }

    let bundle_identifier = &context.config().identifier;

    let runtime_state = RuntimeState::new(bundle_identifier.as_str())?;

    let config_path = match &cli.config {
        Some(config_path) => config_path.clone(),
        None => runtime_state.config_dir.join("config.toml"),
    };
    let mut app_config = AppConfig::load(config_path)?;
    app_config.merge(&cli);

    #[cfg(not(target_os = "macos"))]
    let app: App<Wry> = build_app(context, &app_config)?;

    #[cfg(target_os = "macos")]
    let mut app: App<Wry> = build_app(context, &app_config)?;

    // if we end up here, it means that single instance plugin didn't pick up
    // and this is the first launch of the app

    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    cli.run(CommandContext::FirstLaunch {
        app,
        app_config: Box::new(app_config),
        runtime_state,
    });

    Ok(())
}
