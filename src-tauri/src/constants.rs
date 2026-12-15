/// Passed to `ClientConfig::new`, which results in client id `external-pass-quark`.
pub const APP_NAME: &str = "quark";

pub const SESSION_DIR_NAME: &str = ".session";

pub const SESSION_FILE_NAME: &str = "session.json";

/// Exists while a login is in progress, so that an interrupted login can be detected
pub const LOGIN_INCOMPLETE_FILE_NAME: &str = "login.incomplete";
