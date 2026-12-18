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
 *  Modified for Quark by Umut Dağ.
 *  Modifications Copyright (c) 2026 Umut Dağ, under the same license.
 *
 *  Based on Proton Pass CLI 2.8.1 (https://github.com/protonpass/pass-cli/tree/2.8.1)
 */

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use parking_lot::RwLock;
use pass::{
    FirstTimeSetupKey,
    auth::{
        AuthEventHandler, Authenticator, ClientConfig, CredentialProvider, PassSessionStore,
        TokioClient, TokioRuntime, post_login::get_user_id_from_store,
    },
    muon::common::sdk::Sdk,
};

use super::QuarkPassClient;
use crate::constants::{APP_NAME, LOGIN_INCOMPLETE_FILE_NAME, SESSION_FILE_NAME};
use crate::proton::features::{
    QuarkClientFeatures, SessionInvalidatedCallback, keyring::KeyringKeyProvider,
};
use crate::proton::storage::{FileSystemSessionStorage, remove_local_data};

/// Everything the Proton crates need for one session folder
pub struct AuthContext {
    session_dir: PathBuf,
    features: Arc<QuarkClientFeatures>,
    authenticator: Authenticator<TokioRuntime>,
    sdk: Sdk,
    client: TokioClient,
    store: Arc<RwLock<PassSessionStore>>,
}

pub enum SavedSession {
    None,
    Valid(Box<QuarkPassClient>),
    /// Left by a login that did not finish
    Incomplete,
    /// Left by a session that ended, whose local data was not removed
    Ended,
}

impl AuthContext {
    pub async fn open(
        session_dir: PathBuf,
        event_handler: Arc<dyn AuthEventHandler>,
        credential_provider: Arc<dyn CredentialProvider>,
        session_invalidated_callback: SessionInvalidatedCallback,
    ) -> Result<Self> {
        let key_provider = Arc::new(KeyringKeyProvider::new(session_dir.clone())?);
        let features = Arc::new(
            QuarkClientFeatures::new(
                session_dir.clone(),
                key_provider,
                session_invalidated_callback,
            )
            .await?,
        );

        let config = create_client_config(session_dir.clone())?;
        let sdk = config.sdk()?;
        let authenticator =
            create_authenticator(features.clone(), config, event_handler, credential_provider)?;
        let (client, store) = authenticator
            .create_client()
            .await
            .context("Error loading the saved session")?;

        Ok(Self {
            session_dir,
            features,
            authenticator,
            sdk,
            client,
            store,
        })
    }

    pub async fn has_session(&self) -> bool {
        self.client.get_session(()).await.is_some()
    }

    pub async fn saved_session(&self) -> Result<SavedSession> {
        let session = match self.client.get_session(()).await {
            Some(session) => session,
            None => {
                if self.session_dir.join(SESSION_FILE_NAME).is_file() {
                    log::warn!("The saved session has ended");
                    return Ok(SavedSession::Ended);
                }

                return Ok(SavedSession::None);
            }
        };

        if !session.is_authenticated().await {
            log::warn!("The saved session is not authenticated");
            return Ok(SavedSession::Incomplete);
        }

        if self.session_dir.join(LOGIN_INCOMPLETE_FILE_NAME).exists() {
            log::warn!("The saved session belongs to a login that did not finish");
            return Ok(SavedSession::Incomplete);
        }

        let (needs_extra_password, account_type) = {
            let store_guard = self.store.read();
            (
                store_guard.needs_extra_password(),
                store_guard.account_type(),
            )
        };
        if needs_extra_password {
            log::warn!("The saved session still needs the extra password");
            return Ok(SavedSession::Incomplete);
        }

        let user_id = get_user_id_from_store(self.store.clone()).await.ok();
        self.features.set_user_id(user_id).await;
        log::info!("Restoring session with AccountType: {account_type:?}");

        Ok(SavedSession::Valid(Box::new(QuarkPassClient::new(
            self.client.clone(),
            self.features.clone(),
            account_type,
            self.sdk.clone(),
        ))))
    }

    pub async fn login(self: Arc<Self>) -> Result<QuarkPassClient> {
        let marker = self.session_dir.join(LOGIN_INCOMPLETE_FILE_NAME);
        tokio::fs::write(&marker, b"")
            .await
            .context("Error marking the login as started")?;

        let (pass_client, passphrase) = self
            .authenticator
            .login_web(
                self.client.clone(),
                self.features.clone(),
                self.store.clone(),
            )
            .await?;

        // pass-cli logs out the users failing this check, quark only reports it for now
        match pass_client.can_use_cli().await {
            Ok(can_use_cli) => log::info!("can_use_cli: {can_use_cli}"),
            Err(err) => log::warn!("can_use_cli check failed: {err:#}"),
        }

        let user_id = get_user_id_from_store(self.store.clone()).await?;
        self.features.set_user_id(Some(user_id)).await;
        pass::bootstrap_event_sync(&pass_client).await;

        self.authenticator
            .complete_login(&pass_client, FirstTimeSetupKey::Passphrase(passphrase))
            .await
            .context("Error in post-login setup")?;
        self.flush_store().await;

        tokio::fs::remove_file(&marker)
            .await
            .context("Error marking the login as finished")?;

        Ok(pass_client)
    }

    pub async fn discard(self: Arc<Self>, end_remote_session: bool) {
        if end_remote_session
            && let Some(session) = self.client.get_session(()).await
            && session.is_authenticated().await
        {
            log::info!("Ending the session on the server");
            session.logout().await;
        }

        // a write still pending after the folder is removed would recreate it
        self.flush_store().await;

        let key_provider = self.features.key_provider.clone();
        let session_dir = self.session_dir.clone();
        // close the database before removing its folder
        drop(self);

        if let Err(err) = key_provider.remove_key().await {
            log::warn!("Could not remove the local key from the keyring: {err:#}");
        }

        if let Err(err) = remove_local_data(&session_dir).await {
            log::error!("Could not remove the local data: {err:#}");
        }
    }

    pub async fn flush_store(&self) {
        let store = self.store.read().clone();
        if let Err(err) = store.flush().await {
            log::error!("Error saving session: {err:#}");
        }
    }

    /// Seconds after which Proton locks the session without requests, as last seen by quark.
    /// `None` if the session has no lock.
    pub fn lock_timeout(&self) -> Option<u32> {
        self.store.read().get_session_lock_after_seconds()
    }

    pub async fn save_lock_timeout(&self, lock_timeout: Option<u32>) -> Result<()> {
        let snapshot = {
            let mut store_guard = self.store.write();
            store_guard.set_session_lock_after_seconds(lock_timeout);
            store_guard.clone()
        };

        snapshot
            .persist_now()
            .await
            .context("Error saving the session lock")
    }
}

fn create_client_config(base_dir: PathBuf) -> Result<ClientConfig> {
    let mut config = ClientConfig::new(base_dir, APP_NAME)?;

    // quark only reads items, so it shouldn't create a vault for accounts without one
    config.post_login_config.create_default_vault = false;

    Ok(config)
}

fn create_authenticator(
    client_features: Arc<QuarkClientFeatures>,
    config: ClientConfig,
    event_handler: Arc<dyn AuthEventHandler>,
    credential_provider: Arc<dyn CredentialProvider>,
) -> Result<Authenticator<TokioRuntime>> {
    let session_file_path = config.base_dir.join(SESSION_FILE_NAME);
    let storage = Arc::new(FileSystemSessionStorage::new(session_file_path));
    let sdk = config.sdk()?;

    Ok(Authenticator::new(
        client_features.key_provider.clone(),
        storage,
        event_handler,
        credential_provider,
        config,
        sdk,
        TokioRuntime::default(),
    ))
}
