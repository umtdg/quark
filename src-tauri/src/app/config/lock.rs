use std::time::Duration;

use serde::{Deserialize, Deserializer};

use crate::serde::duration;

const MIN_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_TIMEOUT: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LockMethod {
    #[default]
    Pin,
    /// Not supported yet, falls back to [`LockMethod::Pin`]
    Biometric,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct LockConfig {
    method: LockMethod,

    /// How long the window stays hidden before the application locks
    #[serde(deserialize_with = "deserialize_timeout")]
    timeout: Duration,
}

impl Default for LockConfig {
    fn default() -> Self {
        Self {
            method: LockMethod::default(),
            timeout: Duration::from_secs(30 * 60),
        }
    }
}

impl LockConfig {
    pub fn method(&self) -> LockMethod {
        self.method
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

fn deserialize_timeout<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    let timeout = duration::deserialize(deserializer)?;
    if !(MIN_TIMEOUT..=MAX_TIMEOUT).contains(&timeout) {
        return Err(serde::de::Error::custom(format!(
            "lock timeout must be between 1m and 4h, got {}s",
            timeout.as_secs()
        )));
    }

    Ok(timeout)
}
