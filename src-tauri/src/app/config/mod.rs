mod global_shortcut;
mod lock;
mod shortcut;

use std::path::Path;

use config::{Config, File, FileFormat};
use log::LevelFilter;
use serde::Deserialize;
use tauri_plugin_global_shortcut::Shortcut;

use crate::app::cli::Cli;
use crate::error::Result;
use crate::serde::log_level;

pub use global_shortcut::{GlobalShortcutAction, GlobalShortcutConfig, GlobalShortcutMap};
pub use lock::{LockConfig, LockMethod};
pub use shortcut::{ShortcutAction, ShortcutConfig, ShortcutMap};

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[serde(with = "log_level")]
    log_level: LevelFilter,

    clear_interval: u32,

    lock: LockConfig,

    #[serde(skip)]
    shortcut_map: ShortcutMap,
    shortcuts: ShortcutConfig,

    #[serde(skip)]
    global_shortcut_map: GlobalShortcutMap,
    global_shortcuts: GlobalShortcutConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        let shortcuts = ShortcutConfig::default();
        let shortcut_map: ShortcutMap = (&shortcuts).into();

        let global_shortcuts = GlobalShortcutConfig::default();
        let global_shortcut_map: GlobalShortcutMap = (&global_shortcuts).into();

        Self {
            log_level: LevelFilter::Info,
            clear_interval: 120,
            lock: LockConfig::default(),
            shortcuts,
            global_shortcuts,
            shortcut_map,
            global_shortcut_map,
        }
    }
}

impl AppConfig {
    pub const FILE_NAME: &str = "config.toml";

    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();

        let config_file = File::from(path).format(FileFormat::Toml).required(false);

        let builder = Config::builder().add_source(config_file);

        let config = builder.build()?;
        let mut app_config: Self = config.try_deserialize()?;
        app_config.shortcut_map = (&app_config.shortcuts).into();
        app_config.global_shortcut_map = (&app_config.global_shortcuts).into();

        Ok(app_config)
    }

    pub fn merge(&mut self, cli: &Cli) {
        if let Some(log_level) = cli.log_level {
            self.log_level = log_level;
        }
    }

    pub fn get_level_filter(&self) -> LevelFilter {
        self.log_level
    }

    pub fn get_clear_interval(&self) -> u32 {
        self.clear_interval
    }

    pub fn get_lock(&self) -> &LockConfig {
        &self.lock
    }

    pub fn get_shortcut_action(&self, shortcut: &Shortcut) -> Option<&ShortcutAction> {
        self.shortcut_map.get(shortcut)
    }

    pub fn get_global_shortcuts(&self) -> Vec<Shortcut> {
        self.global_shortcut_map.keys().cloned().collect()
    }

    pub fn get_global_shortcut_action(&self, shortcut: &Shortcut) -> Option<&GlobalShortcutAction> {
        self.global_shortcut_map.get(shortcut)
    }
}
