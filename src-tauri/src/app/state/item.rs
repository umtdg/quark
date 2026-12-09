use crate::error::{Error, Result};
use crate::item::{Item, ItemRef};

/// Placeholder until items are fetched through the Proton crates
#[derive(Debug, Default)]
pub struct ItemState;

impl ItemState {
    pub fn new() -> Self {
        Self
    }

    pub fn get_item_refs(&self) -> Result<Vec<ItemRef>> {
        Ok(Vec::new())
    }

    pub fn get_by_ref(&self, _item_ref: &ItemRef) -> Result<Option<Item>> {
        Err(Error::NotAvailable("Copying items"))
    }
}
