pub(crate) mod item_ref;
pub(crate) mod zeroizing;

pub use item_ref::{FieldSource, ItemRef, ItemRefData};
pub use zeroizing::ZeroizingItem;

/// What the copy actions copy, per item type:
///
/// | Type        | Primary           | Secondary     | Alt           |
/// |-------------|-------------------|---------------|---------------|
/// | Login       | username or email | password      | TOTP code     |
/// | Credit card | number            | security code | expiry date   |
/// | Alias       | alias address     |               |               |
/// | Identity    | full name         | email         | phone number  |
/// | Wi-Fi       | network name      | password      |               |
#[derive(Clone, Copy, Debug)]
pub enum CopyField {
    Primary,
    Secondary,
    Alt,
}
