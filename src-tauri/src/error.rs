#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("JSON serialization/deserialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{0:#}")]
    Pass(#[from] anyhow::Error),

    #[error("You are not logged in")]
    NotLoggedIn,

    #[error("A login is already in progress")]
    LoginInProgress,

    #[error("Login was cancelled")]
    LoginCancelled,

    #[error("No extra password was requested")]
    ExtraPasswordNotRequested,

    #[error("The item no longer exists. Refresh the items and try again")]
    ItemNotFound,

    #[error("Platform is not supported")]
    PlatformNotSupported,

    #[error("Configuration error: {0}")]
    Config(#[from] config::ConfigError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Error when locking mutex for {0}")]
    TryLock(String),

    #[error("Application is locked")]
    Locked,

    #[error(
        "Could not lock. Quit Quark from the tray and start it again, as it always starts locked"
    )]
    LockFailed,

    #[error("The PIN must be {} digits", crate::proton::lock::PIN_LENGTH)]
    InvalidPin,

    #[error("Incorrect PIN, try again")]
    IncorrectPin,

    #[error("Signed out after too many incorrect PIN attempts")]
    TooManyPinAttempts,

    #[error("Create a PIN first")]
    PinRequired,

    #[error("This session already has a PIN")]
    PinAlreadyCreated,

    #[error("Your session has ended. Sign in again")]
    SessionEnded,

    #[error("Could not reach Proton: {0:#}")]
    ProtonUnreachable(anyhow::Error),

    #[error("Tauri error: {0}")]
    Tauri(#[from] tauri::Error),

    #[error("Clipboard error: {0}")]
    Clipboard(#[from] tauri_plugin_clipboard_manager::Error),

    #[error("Window error: {0}")]
    Window(String),

    #[error("TOTP error: {0}")]
    Totp(String),

    #[error("Invalid shortcut: {0}")]
    ShortcutParse(#[from] global_hotkey::hotkey::HotKeyParseError),

    #[error("Error when registering shortcuts: {0}")]
    ShortcutPlugin(#[from] tauri_plugin_global_shortcut::Error),
}

impl serde::Serialize for Error {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum KeyringKeyError {
    #[error("Access to the system keyring was denied")]
    AccessDenied,

    #[error("The local encryption key is missing, but data encrypted with it exists")]
    KeyMissingWithLocalData,
}
