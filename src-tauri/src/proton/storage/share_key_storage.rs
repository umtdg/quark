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
 *  - pass-cli/src/storage/share_key_storage.rs
 *
 *  Changes: `let ... else` instead of `match`, and logs through `log` instead of `tracing`.
 */

use std::sync::Arc;

use anyhow::Result;
use pass::domain::{DecryptedShareKey, ShareId, ShareKeyStorage};
use pass_db::{DatabaseManager, ShareKeyModel};
use tokio::sync::RwLock;

pub struct DatabaseShareKeyStorage {
    db: DatabaseManager,
    user_id: Arc<RwLock<Option<String>>>,
}

impl DatabaseShareKeyStorage {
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
impl ShareKeyStorage for DatabaseShareKeyStorage {
    async fn get_share_keys(&self, share_id: &ShareId) -> Result<Option<Vec<DecryptedShareKey>>> {
        let user_id = self.user_id.read().await.clone();
        let Some(user_id) = user_id else {
            return Ok(None);
        };

        let models = ShareKeyModel::get_by_share_id(&self.db, &user_id, share_id.value()).await?;

        if models.is_empty() {
            return Ok(None);
        }

        let keys = models
            .into_iter()
            .map(|model| DecryptedShareKey::new(model.key_rotation, model.share_key))
            .collect();

        Ok(Some(keys))
    }

    async fn store_share_keys(
        &self,
        share_id: &ShareId,
        share_keys: Vec<DecryptedShareKey>,
    ) -> Result<()> {
        let user_id = self.user_id.read().await.clone();
        let Some(user_id) = user_id else {
            log::warn!("No user_id set, skipping share key storage");
            return Ok(());
        };

        for key in share_keys {
            ShareKeyModel::insert(
                &self.db,
                &user_id,
                share_id.value(),
                key.key_rotation,
                key.key().to_vec(),
            )
            .await?;
        }

        Ok(())
    }
}
