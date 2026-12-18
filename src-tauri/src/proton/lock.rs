use crate::error::{Error, Result};

pub const PIN_LENGTH: usize = 6;

pub fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() == PIN_LENGTH && pin.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(())
    } else {
        Err(Error::InvalidPin)
    }
}
