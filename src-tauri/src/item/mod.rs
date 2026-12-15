pub(crate) mod item_ref;
pub(crate) mod zeroizing;

pub use item_ref::{FieldSource, ItemRef, ItemRefData};
pub use zeroizing::ZeroizingItem;

#[derive(Clone, Copy, Debug)]
pub enum CopyField {
    Primary,
    Secondary,
    Alt,
}
