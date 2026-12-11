use std::time::{SystemTime, UNIX_EPOCH};

use pass::proton_pass_common::totp::TOTP;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Error, Result};

#[derive(Debug, Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
pub struct ItemLogin {
    pub email: String,
    pub username: String,
    pub password: String,
    pub urls: Vec<String>,
    pub totp_uri: String,
}

impl ItemLogin {
    pub fn get_login(&self) -> &str {
        if !self.username.is_empty() {
            &self.username
        } else {
            &self.email
        }
    }

    pub fn get_totp_code(&self) -> Result<String> {
        // `TOTP::from_uri` takes any text that isn't a URI as the secret, even an empty one
        if self.totp_uri.trim().is_empty() {
            return Err(Error::Totp("the item has no TOTP".into()));
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|err| Error::Totp(err.to_string()))?
            .as_secs();

        let mut totp =
            TOTP::from_uri(&self.totp_uri).map_err(|err| Error::Totp(format!("{err:?}")))?;
        let code = totp.generate_token(now);
        totp.secret.zeroize();

        code.map_err(|err| Error::Totp(format!("{err:?}")))
    }
}
