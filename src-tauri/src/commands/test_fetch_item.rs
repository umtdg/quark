//! TODO(umtdg): Remove after items are fetched through the Proton
//! crates: checks that the session can fetch and decrypt an item.

use anyhow::Context;
use pass::domain::{ItemContent, ItemId};
use tauri::{AppHandle, Emitter, Runtime, State};
use zeroize::Zeroize;

use crate::app::state::AuthState;
use crate::error::Result;
use crate::proton::auth::QuarkPassClient;

const TEST_VAULT_ID: &str =
    "N5A6g8SCa30BGSEqQwlbsfqBgU7Pttx_RbJC__l_kTdKjDMk21x4aI1PqL7-RqmkgH7NhDZ81W9tfCLQ4cHZiQ==";
const TEST_ITEM_ID: &str =
    "kRCH1g561NFR7fEBOt7QT_zbhHwFK-RqIufKZUyrLuCDhp-empLNM1mim9VmnWSVBGjRiVLI0SQcGK3etBbC5A==";

#[tauri::command]
pub async fn test_fetch_item<R: Runtime>(
    app: AppHandle<R>,
    auth_state: State<'_, AuthState>,
) -> Result<()> {
    let pass_client = auth_state.pass_client()?;

    match fetch_test_item(&pass_client).await {
        Ok(()) => {
            log::info!("Fetched and decrypted the test item");
            Ok(())
        }
        Err(err) => {
            if auth_state.handle_session_invalidated(&err).await? {
                app.emit("state-changed", None::<&str>)?;
            }

            Err(err.into())
        }
    }
}

async fn fetch_test_item(pass_client: &QuarkPassClient) -> anyhow::Result<()> {
    let share_id = pass_client
        .list_vaults()
        .await
        .context("Error listing vaults")?
        .into_iter()
        .find(|vault| {
            vault.id.to_string() == TEST_VAULT_ID || vault.share_id.to_string() == TEST_VAULT_ID
        })
        .context("The test vault was not found")?
        .share_id;

    let mut details = pass_client
        .view_item(&share_id, &ItemId::new(TEST_ITEM_ID.to_string()))
        .await
        .context("Error fetching the test item")?;

    // the item types don't implement `Zeroize`
    let data = &mut details.item.content;
    data.title.zeroize();
    data.note.zeroize();
    match &mut data.content {
        ItemContent::Login(login) => {
            login.email.zeroize();
            login.username.zeroize();
            login.password.zeroize();
            login.totp_uri.zeroize();
        }
        ItemContent::CreditCard(card) => {
            card.number.zeroize();
            card.verification_number.zeroize();
            card.pin.zeroize();
        }
        _ => {}
    }

    Ok(())
}
