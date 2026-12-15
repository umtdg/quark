use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use tokio::sync::Mutex as AsyncMutex;

use crate::error::{Error, Result};
use crate::item::ItemRef;
use crate::proton::auth::QuarkPassClient;
use crate::proton::items::list_items;

/// The items shown in the list, kept in memory only. Secrets are not kept, they are fetched
/// on each copy.
#[derive(Default)]
pub struct ItemState {
    item_refs: RwLock<HashMap<String, ItemRef>>,

    /// Increased by `clear`, so that a refresh started before doesn't store its items
    clear_count: AtomicU64,

    /// Increased by each refresh that stores its items, so that a refresh that waited for
    /// another one doesn't repeat it
    refresh_count: AtomicU64,

    refresh_lock: AsyncMutex<()>,
}

type ReadGuard<'a> = RwLockReadGuard<'a, HashMap<String, ItemRef>>;
type WriteGuard<'a> = RwLockWriteGuard<'a, HashMap<String, ItemRef>>;

impl ItemState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_item_refs(&self) -> Result<Vec<ItemRef>> {
        Ok(self.read_item_refs()?.values().cloned().collect())
    }

    pub fn get(&self, composite_key: &str) -> Result<Option<ItemRef>> {
        Ok(self.read_item_refs()?.get(composite_key).cloned())
    }

    /// Replaces the items with the ones Proton lists. If a refresh is already running, waits
    /// for it, and only refreshes again if it failed.
    pub async fn refresh(&self, pass_client: &QuarkPassClient) -> Result<()> {
        let refresh_count = self.refresh_count.load(Ordering::SeqCst);
        let _refresh_guard = self.refresh_lock.lock().await;
        if self.refresh_count.load(Ordering::SeqCst) != refresh_count {
            log::debug!("Items were refreshed while waiting");
            return Ok(());
        }

        let clear_count = self.clear_count.load(Ordering::SeqCst);

        log::info!("Refreshing items");
        let item_refs: HashMap<String, ItemRef> = list_items(pass_client)
            .await?
            .iter()
            .filter_map(|item| ItemRef::from_proton(item))
            .map(|item_ref| (item_ref.composite_key(), item_ref))
            .collect();

        let mut current = self.write_item_refs()?;
        if self.clear_count.load(Ordering::SeqCst) != clear_count {
            log::info!("Dropping the refreshed items, as the session ended meanwhile");
            return Ok(());
        }

        log::info!("Refreshed {} item(s)", item_refs.len());
        *current = item_refs;
        self.refresh_count.fetch_add(1, Ordering::SeqCst);

        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        let mut current = self.write_item_refs()?;
        self.clear_count.fetch_add(1, Ordering::SeqCst);
        current.clear();

        Ok(())
    }

    fn read_item_refs(&self) -> Result<ReadGuard<'_>> {
        log::trace!("Waiting items for read");
        self.item_refs
            .read()
            .map_err(|_| Error::TryLock("items".into()))
    }

    fn write_item_refs(&self) -> Result<WriteGuard<'_>> {
        log::trace!("Waiting items for write");
        self.item_refs
            .write()
            .map_err(|_| Error::TryLock("items".into()))
    }
}
