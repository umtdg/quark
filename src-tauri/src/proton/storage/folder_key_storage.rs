/*
 *  Copyright (c) 2026 Proton AG
 *  This file is part of Proton AG and Proton Pass.
 *
 *  Proton Pass is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation, either version 3 of the License, or
 *  (at your option) any later version.
 *
 *  Proton Pass is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with Proton Pass.  If not, see <https://www.gnu.org/licenses/>.
 *
 */

/*
 *  Modified for Quark by Umut Dağ, 2026-12-09.
 *  Modifications Copyright (c) 2026 Umut Dağ, under the same license.
 *
 *  Based on Proton Pass CLI 2.8.1 (https://github.com/protonpass/pass-cli/tree/2.8.1):
 *  - pass-cli/src/storage/folder_key_storage.rs
 *
 *  Changes: `let ... else` instead of `match`, and logs through `log` instead of `tracing`.
 */

use std::sync::Arc;

use anyhow::Result;
use pass::domain::{DecryptedFolderKey, FolderId, FolderKeyStorage, ShareId};
use pass_db::{DatabaseManager, FolderKeyModel};
use tokio::sync::RwLock;

pub struct DatabaseFolderKeyStorage {
    db: DatabaseManager,
    user_id: Arc<RwLock<Option<String>>>,
}

impl DatabaseFolderKeyStorage {
    pub fn new(db: DatabaseManager) -> Self {
        Self {
            db,
            user_id: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn set_user_id(&self, user_id: Option<String>) {
        *self.user_id.write().await = user_id;
    }
}

#[async_trait::async_trait]
impl FolderKeyStorage for DatabaseFolderKeyStorage {
    async fn get_folder_keys(
        &self,
        share_id: &ShareId,
        folder_id: &FolderId,
    ) -> Result<Option<Vec<DecryptedFolderKey>>> {
        let user_id = self.user_id.read().await.clone();
        let Some(user_id) = user_id else {
            return Ok(None);
        };

        let models = FolderKeyModel::get_by_folder_id(
            &self.db,
            &user_id,
            share_id.value(),
            folder_id.value(),
        )
        .await?;

        if models.is_empty() {
            return Ok(None);
        }

        let keys = models
            .into_iter()
            .map(|model| DecryptedFolderKey::new(model.key_rotation, model.folder_key))
            .collect();

        Ok(Some(keys))
    }

    async fn store_folder_keys(
        &self,
        share_id: &ShareId,
        folder_id: &FolderId,
        folder_keys: Vec<DecryptedFolderKey>,
    ) -> Result<()> {
        let user_id = self.user_id.read().await.clone();
        let Some(user_id) = user_id else {
            log::warn!("No user_id set, skipping folder key storage");
            return Ok(());
        };

        for key in folder_keys {
            FolderKeyModel::insert(
                &self.db,
                &user_id,
                share_id.value(),
                folder_id.value(),
                key.key_rotation,
                key.key().to_vec(),
            )
            .await?;
        }

        Ok(())
    }
}
