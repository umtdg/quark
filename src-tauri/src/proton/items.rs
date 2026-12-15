use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use pass::domain::{
    CreditCardItem, IdentityItem, Item, ItemContent, ItemId, ItemState, LoginItem, ShareId,
};
use pass::proton_pass_common::totp::TOTP;
use zeroize::{Zeroize, Zeroizing};

use crate::error::{self, Error};
use crate::item::{CopyField, ZeroizingItem};
use crate::proton::auth::QuarkPassClient;

/// Lists the items of every share, including the items and folders shared directly.
///
/// The library's cache is cleared first, as it would serve an earlier listing without asking
/// the server, and after each share, as it holds the secrets of all the share's items.
pub async fn list_items(pass_client: &QuarkPassClient) -> Result<Vec<ZeroizingItem>> {
    pass_client.clear_cache().await;

    let shares = pass_client
        .list_shares()
        .await
        .context("Error listing shares")?;

    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for share in shares {
        let listed = pass_client.list_items(&share.id).await;
        pass_client.clear_items_cache(&share.id).await;

        let listed =
            listed.with_context(|| format!("Error listing the items of share {}", share.id))?;
        log::debug!("Listed {} item(s) of share {}", listed.len(), share.id);

        for item in listed.into_iter().map(ZeroizingItem::from) {
            // an item shared directly is also listed through the share of its vault
            if seen.insert((item.vault_id.clone(), item.id.clone())) {
                items.push(item);
            }
        }
    }

    Ok(items)
}

/// Fetches an item to copy one of its secrets. Returns `None` if quark no longer lists the
/// item, e.g. because it was trashed.
pub async fn fetch_item(
    pass_client: &QuarkPassClient,
    share_id: &str,
    item_id: &str,
) -> Result<Option<ZeroizingItem>> {
    let share_id = ShareId::new(share_id.to_string());
    let share = pass_client
        .get_share(&share_id)
        .await
        .context("Error getting the share of the item")?;

    if share.should_hide_sensitive_content() {
        bail!("Copying the secrets of this item is not allowed by your organization's policy");
    }

    let details = pass_client
        .view_item(&share_id, &ItemId::new(item_id.to_string()))
        .await
        .context("Error fetching the item")?;

    let item = ZeroizingItem::from(details.item);
    Ok(item.is_listed().then_some(item))
}

/// Reports to the organization's activity log that the item was read. Does nothing for
/// accounts that are not on a Business plan.
pub async fn report_read(pass_client: &QuarkPassClient, share_id: &str, item_id: &str) {
    pass_client
        .mark_item_read(
            &ShareId::new(share_id.to_string()),
            &ItemId::new(item_id.to_string()),
        )
        .await;
}

pub trait ItemExt {
    /// Whether quark lists the item: it isn't trashed, and quark lists its type
    fn is_listed(&self) -> bool;

    /// The values that are fetched on each copy. The values shown in the list are copied
    /// without fetching the item, see [`crate::item::ItemRefData::field_source`].
    fn get_copy_value(&self, field: CopyField) -> error::Result<Option<Zeroizing<String>>>;
}

impl ItemExt for Item {
    fn is_listed(&self) -> bool {
        self.state == ItemState::Active
            && matches!(
                self.content.content,
                ItemContent::Login(_)
                    | ItemContent::CreditCard(_)
                    | ItemContent::Identity(_)
                    | ItemContent::Wifi(_)
            )
    }

    fn get_copy_value(&self, field: CopyField) -> error::Result<Option<Zeroizing<String>>> {
        log::trace!("Get {field:?} field from item");

        let value = match (&self.content.content, field) {
            (ItemContent::Login(login), CopyField::Secondary) => login.password.clone(),
            (ItemContent::Login(login), CopyField::Alt) => {
                return Ok(login.get_totp_code()?.map(Zeroizing::new));
            }
            (ItemContent::CreditCard(card), CopyField::Primary) => card.number.clone(),
            (ItemContent::CreditCard(card), CopyField::Secondary) => {
                card.verification_number.clone()
            }
            (ItemContent::CreditCard(card), CopyField::Alt) => card.expiration_date.clone(),
            (ItemContent::Identity(identity), CopyField::Alt) => identity.phone_number.clone(),
            (ItemContent::Wifi(wifi), CopyField::Secondary) => wifi.password.clone(),
            _ => return Ok(None),
        };

        Ok(Some(Zeroizing::new(value)))
    }
}

pub trait LoginItemExt {
    /// Returns `None` if the login has no TOTP
    fn get_totp_code(&self) -> error::Result<Option<String>>;
}

impl LoginItemExt for LoginItem {
    fn get_totp_code(&self) -> error::Result<Option<String>> {
        // Prevents TOTP::generate_token from failing on an empty TOTP uri
        if self.totp_uri.trim().is_empty() {
            return Ok(None);
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|err| Error::Totp(err.to_string()))?
            .as_secs();

        let mut totp =
            TOTP::from_uri(&self.totp_uri).map_err(|err| Error::Totp(format!("{err:?}")))?;
        let code = totp.generate_token(now);
        totp.secret.zeroize();

        code.map(Some)
            .map_err(|err| Error::Totp(format!("{err:?}")))
    }
}

pub trait CreditCardItemExt {
    /// The last digits of the number, up to 4 digits
    fn get_last_digits(&self) -> String;
}

impl CreditCardItemExt for CreditCardItem {
    fn get_last_digits(&self) -> String {
        let digits: Vec<char> = self.number.chars().filter(char::is_ascii_digit).collect();
        digits[digits.len().saturating_sub(4)..].iter().collect()
    }
}

pub trait IdentityItemExt {
    fn get_full_name(&self) -> String;
}

impl IdentityItemExt for IdentityItem {
    fn get_full_name(&self) -> String {
        if !self.full_name.trim().is_empty() {
            return self.full_name.clone();
        }

        [
            self.first_name.as_str(),
            self.middle_name.as_str(),
            self.last_name.as_str(),
        ]
        .into_iter()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
    }
}
