use std::ops::Deref;

use pass::domain::{CustomSection, Item, ItemContent, ItemData, ItemExtraFieldContent};
use zeroize::Zeroize;

/// An item of the Proton crates whose secrets are wiped when it's dropped. The item types of
/// the Proton crates don't implement `Zeroize`, so the fields that may hold secrets are wiped
/// one by one.
pub struct ZeroizingItem(Item);

impl From<Item> for ZeroizingItem {
    fn from(item: Item) -> Self {
        Self(item)
    }
}

impl Deref for ZeroizingItem {
    type Target = Item;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for ZeroizingItem {
    fn drop(&mut self) {
        wipe(&mut self.0.content);
    }
}

fn wipe(data: &mut ItemData) {
    data.note.zeroize();
    for field in &mut data.extra_fields {
        wipe_extra_field(&mut field.content);
    }

    match &mut data.content {
        ItemContent::Login(login) => {
            login.password.zeroize();
            login.totp_uri.zeroize();
            for passkey in &mut login.passkeys {
                passkey.content.zeroize();
            }
        }
        ItemContent::CreditCard(card) => {
            card.number.zeroize();
            card.verification_number.zeroize();
            card.expiration_date.zeroize();
            card.pin.zeroize();
        }
        ItemContent::Identity(identity) => {
            identity.phone_number.zeroize();
            identity.social_security_number.zeroize();
            identity.passport_number.zeroize();
            identity.license_number.zeroize();
            wipe_sections(&mut identity.extra_sections);
        }
        ItemContent::Wifi(wifi) => {
            wifi.password.zeroize();
            wipe_sections(&mut wifi.sections);
        }
        ItemContent::SshKey(ssh_key) => {
            ssh_key.private_key.zeroize();
            wipe_sections(&mut ssh_key.sections);
        }
        ItemContent::Custom(custom) => wipe_sections(&mut custom.sections),
        ItemContent::Note(_) | ItemContent::Alias(_) => {}
    }
}

fn wipe_sections(sections: &mut [CustomSection]) {
    for section in sections {
        for field in &mut section.section_fields {
            wipe_extra_field(&mut field.content);
        }
    }
}

fn wipe_extra_field(content: &mut ItemExtraFieldContent) {
    match content {
        ItemExtraFieldContent::Text(value)
        | ItemExtraFieldContent::Hidden(value)
        | ItemExtraFieldContent::Totp(value) => value.zeroize(),
        ItemExtraFieldContent::Timestamp(_) => {}
    }
}
