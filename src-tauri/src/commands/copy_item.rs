use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_clipboard_manager::ClipboardExt;
use zeroize::Zeroizing;

use crate::app::QuarkAppExt;
use crate::app::config::AppConfig;
use crate::app::state::{AuthState, ItemState, RuntimeState};
use crate::error::{Error, Result};
use crate::item::{CopyField, FieldSource, ItemRef};
use crate::proton::items::{ItemExt, fetch_item, report_read};

/// Copies `field` of the item. Returns false if the item has nothing to copy for it.
///
/// | Type        | Primary           | Secondary     | Alt           |
/// |-------------|-------------------|---------------|---------------|
/// | Login       | username or email | password      | TOTP code     |
/// | Credit card | number            | security code | expiry date   |
/// | Identity    | full name         | email         | phone number  |
/// | Wi-Fi       | network name      | password      |               |
pub(super) async fn copy_item<R: Runtime>(
    app: AppHandle<R>,
    item_ref: ItemRef,
    field: CopyField,
) -> Result<bool> {
    let item_ref = match app.state::<ItemState>().get(&item_ref.composite_key())? {
        Some(item_ref) => item_ref,
        None => {
            log::debug!(
                "No item matching composite key {:?}. Item may have been deleted since the last refresh",
                item_ref.composite_key()
            );
            return Err(Error::ItemNotFound);
        }
    };

    let (value, pass_client) = match item_ref.data.field_source(field) {
        FieldSource::None => return Ok(false),
        FieldSource::Memory(value) => (Some(Zeroizing::new(value.to_string())), None),
        FieldSource::Proton => {
            let pass_client = app.state::<AuthState>().pass_client()?;
            let item = fetch_item(&pass_client, &item_ref.share_id, &item_ref.id)
                .await
                .inspect_err(|_| {
                    tauri::async_runtime::spawn(app.check_lock());
                })?
                .ok_or(Error::ItemNotFound)?;

            (item.get_copy_value(field)?, Some(pass_client))
        }
    };

    if let Some(pass_client) = pass_client {
        tauri::async_runtime::spawn(async move {
            report_read(&pass_client, &item_ref.share_id, &item_ref.id).await;
        });
    }

    let value = match value.filter(|value| !value.is_empty()) {
        Some(value) => value,
        None => return Ok(false),
    };

    app.clipboard().write_secret(value.as_str())?;
    app.hide_window()?;

    let clear_interval = Duration::from_secs(app.state::<AppConfig>().get_clear_interval() as u64);
    app.state::<RuntimeState>()
        .reset_clear_clipboard_handler(&app, clear_interval)?;

    Ok(true)
}
