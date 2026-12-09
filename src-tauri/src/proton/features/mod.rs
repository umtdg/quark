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
 *  - pass-cli/src/features/mod.rs
 *
 *  Changes: `CliClientFeatures` renamed to `QuarkClientFeatures`, which receives its
 *  key provider (only the keyring one is used); no telemetry; `on_session_invalidated`
 *  only logs, as Quark removes the local data itself.
 */

pub(crate) mod keyring;

use std::path::PathBuf;
use std::sync::Arc;

use crate::proton::storage::{
    DatabaseCoreEventStorage, DatabaseFolderKeyStorage, DatabaseOrganizationPolicyStorage,
    DatabaseShareKeyStorage, QuarkDataStorage,
};
use anyhow::{Context, Result};
use pass::{
    ClientFeatures, LocalKeyProvider,
    domain::{
        AccountCrypto, DataStorage, FsStorage, NoopTelemetryHandler, PgpCrypto, TelemetryHandler,
    },
    pgp::{NativePgpCrypto, ProtonAccountCrypto},
};
use pass_db::DatabaseManager;
use pass_fs::RealFsStorage;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct QuarkClientFeatures {
    pub base_dir: PathBuf,
    pub storage: Arc<RealFsStorage>,
    pub key_provider: Arc<dyn LocalKeyProvider>,
    pub telemetry_handler: Arc<NoopTelemetryHandler>,
    pub data_storage: Arc<dyn DataStorage>,
    pub share_key_storage: Arc<DatabaseShareKeyStorage>,
    pub folder_key_storage: Arc<DatabaseFolderKeyStorage>,
    pub core_event_storage: Arc<DatabaseCoreEventStorage>,
    pub organization_policy_storage: Arc<DatabaseOrganizationPolicyStorage>,
    pub user_id: Arc<RwLock<Option<String>>>,

    #[allow(dead_code)]
    pub database_manager: DatabaseManager,
}

impl QuarkClientFeatures {
    pub async fn new(base_dir: PathBuf, key_provider: Arc<dyn LocalKeyProvider>) -> Result<Self> {
        // Get the encryption key for the database
        let encryption_key = key_provider
            .get_key()
            .await
            .context("Failed to get encryption key for database")?;

        // Initialize encrypted database with the key
        let db = DatabaseManager::new(base_dir.clone(), encryption_key)
            .await
            .context("Failed to initialize database")?;

        // Initialize storage
        let share_key_storage = Arc::new(DatabaseShareKeyStorage::new(db.clone()));
        let folder_key_storage = Arc::new(DatabaseFolderKeyStorage::new(db.clone()));
        let core_event_storage = Arc::new(DatabaseCoreEventStorage::new(db.clone()));
        let organization_policy_storage =
            Arc::new(DatabaseOrganizationPolicyStorage::new(db.clone()));
        let data_storage: Arc<dyn DataStorage> = Arc::new(QuarkDataStorage::new(
            share_key_storage.clone(),
            folder_key_storage.clone(),
            core_event_storage.clone(),
            organization_policy_storage.clone(),
        ));

        Ok(Self {
            storage: Arc::new(RealFsStorage::new(base_dir.clone())),
            telemetry_handler: Arc::new(NoopTelemetryHandler),
            database_manager: db,
            user_id: Arc::new(RwLock::new(None)),
            base_dir,
            data_storage,
            share_key_storage,
            folder_key_storage,
            core_event_storage,
            organization_policy_storage,
            key_provider,
        })
    }

    pub async fn set_user_id(&self, user_id: Option<String>) {
        {
            let mut user_id_guard = self.user_id.write().await;
            *user_id_guard = user_id.clone();
        }
        self.share_key_storage.set_user_id(user_id.clone()).await;
        self.folder_key_storage.set_user_id(user_id.clone()).await;
        self.core_event_storage.set_user_id(user_id.clone()).await;
        self.organization_policy_storage.set_user_id(user_id).await;
    }

    #[allow(dead_code)]
    pub async fn get_user_id(&self) -> Option<String> {
        self.user_id.read().await.clone()
    }
}

#[async_trait::async_trait]
impl ClientFeatures for QuarkClientFeatures {
    async fn get_local_key_provider(&self) -> Result<Arc<dyn LocalKeyProvider>> {
        Ok(self.key_provider.clone())
    }

    async fn get_account_crypto(&self) -> Arc<dyn AccountCrypto> {
        Arc::new(ProtonAccountCrypto)
    }

    async fn get_fs(&self) -> Arc<dyn FsStorage> {
        self.storage.clone()
    }

    async fn get_pgp_crypto(&self) -> Arc<dyn PgpCrypto> {
        Arc::new(NativePgpCrypto)
    }

    async fn get_telemetry_handler(&self) -> Arc<dyn TelemetryHandler> {
        self.telemetry_handler.clone()
    }

    async fn get_data_storage(&self) -> Result<Arc<dyn DataStorage>> {
        Ok(self.data_storage.clone())
    }

    async fn on_session_invalidated(&self) -> Result<()> {
        // local data is removed by `AuthState`, after the session store is flushed
        log::warn!("Proton ended the session");
        Ok(())
    }
}
