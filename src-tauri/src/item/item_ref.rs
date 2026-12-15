use std::hash::Hash;

use pass::domain::{Item, ItemContent};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::item::CopyField;
use crate::proton::items::{CreditCardItemExt, IdentityItemExt, ItemExt};

/// What the list shows and searches for an item, which is all quark keeps of it
#[derive(Clone, Debug, Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ItemRefData {
    Login {
        username: String,
        email: String,
        urls: Vec<String>,
    },
    CreditCard {
        last_digits: String,
    },
    Identity {
        full_name: String,
        email: String,
    },
    Wifi {
        ssid: String,
    },
}

pub enum FieldSource<'a> {
    /// Shown in the list, so copied without fetching the item
    Memory(&'a str),
    /// Fetched from Proton on each copy, see [`ItemExt::get_copy_value`]
    Proton,
    /// The item type has nothing to copy for the field
    None,
}

impl ItemRefData {
    pub fn field_source(&self, field: CopyField) -> FieldSource<'_> {
        match (self, field) {
            (
                ItemRefData::Login {
                    username, email, ..
                },
                CopyField::Primary,
            ) => FieldSource::Memory(if !username.is_empty() {
                username
            } else {
                email
            }),
            (ItemRefData::Login { .. }, CopyField::Secondary | CopyField::Alt) => {
                FieldSource::Proton
            }
            (ItemRefData::CreditCard { .. }, _) => FieldSource::Proton,
            (ItemRefData::Identity { full_name, .. }, CopyField::Primary) => {
                FieldSource::Memory(full_name)
            }
            (ItemRefData::Identity { email, .. }, CopyField::Secondary) => {
                FieldSource::Memory(email)
            }
            (ItemRefData::Identity { .. }, CopyField::Alt) => FieldSource::Proton,
            (ItemRefData::Wifi { ssid }, CopyField::Primary) => FieldSource::Memory(ssid),
            (ItemRefData::Wifi { .. }, CopyField::Secondary) => FieldSource::Proton,
            (ItemRefData::Wifi { .. }, _) => FieldSource::None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
pub struct ItemRef {
    pub id: String,
    pub share_id: String,
    pub title: String,
    pub data: ItemRefData,
}

impl ItemRef {
    /// Returns `None` for the items quark doesn't list, see [`ItemExt::is_listed`]
    pub fn from_proton(item: &Item) -> Option<Self> {
        if !item.is_listed() {
            return None;
        }

        let data = match &item.content.content {
            ItemContent::Login(login) => ItemRefData::Login {
                username: login.username.clone(),
                email: login.email.clone(),
                urls: login.urls.clone(),
            },
            ItemContent::CreditCard(card) => ItemRefData::CreditCard {
                last_digits: card.get_last_digits(),
            },
            ItemContent::Identity(identity) => ItemRefData::Identity {
                full_name: identity.get_full_name(),
                email: identity.email.clone(),
            },
            ItemContent::Wifi(wifi) => ItemRefData::Wifi {
                ssid: wifi.ssid.clone(),
            },
            ItemContent::Alias(_)
            | ItemContent::Note(_)
            | ItemContent::SshKey(_)
            | ItemContent::Custom(_) => {
                return None;
            }
        };

        Some(Self {
            id: item.id.to_string(),
            share_id: item.share_id.to_string(),
            title: item.content.title.clone(),
            data,
        })
    }

    pub fn composite_key(&self) -> String {
        format!("{}/{}", self.share_id, self.id)
    }
}

impl Eq for ItemRef {}

impl PartialEq for ItemRef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.share_id == other.share_id
    }
}

impl Hash for ItemRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.share_id.hash(state);
    }
}
