//! Quark locks with Proton's session lock: the PIN is registered with Proton, which verifies
//! it, refuses the session's requests while it is locked, and ends the session after too many
//! incorrect PINs.

use crate::error::{Error, Result};

/// Same length as the PINs of Proton Pass
pub const PIN_LENGTH: usize = 6;

pub fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() == PIN_LENGTH && pin.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(())
    } else {
        Err(Error::InvalidPin)
    }
}

/// Whether the request failed before Proton could answer it, e.g. because the network is
/// down. Requests that Proton answered with an error fail without a transport error.
pub fn is_unreachable(err: &anyhow::Error) -> bool {
    err.chain()
        .any(|cause| cause.downcast_ref::<pass::muon::Error>().is_some())
}
