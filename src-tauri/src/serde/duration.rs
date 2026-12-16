use std::time::Duration;

use jiff::SignedDuration;
use serde::{Deserialize, Deserializer};

/// Deserializes a duration written like `"30m"`, `"1h 30m"` or `"PT30M"`
pub fn deserialize<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    let duration = SignedDuration::deserialize(deserializer)?;

    Duration::try_from(duration).map_err(|_| {
        serde::de::Error::custom(format!("duration {duration:#} must not be negative"))
    })
}
