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
 *  - pass-cli/src/features/keyring.rs
 *
 *  Changes: own keyring service, credential and environment variable names; the
 *  D-Bus Secret Service is the default Linux backend; keyring failures are returned as
 *  `KeyringKeyError` instead of ending the process; no migration of legacy credentials;
 *  logs through `log` instead of `tracing`.
 */

use std::path::PathBuf;

use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use keyring_core::{Entry, Error as KeyringError};
use pass::LocalKeyProvider;
use pass::domain::LocalKey;
use pass::domain::utils::xor_key_multibyte;
use pass_db::DATABASE_NAME;
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;

use crate::constants::SESSION_FILE_NAME;
use crate::error::KeyringKeyError;

const KEYRING_SERVICE_NAME: &str = "QuarkQuickAccess";
const KEYRING_CREDENTIAL_NAME: &str = "quark-local-key";
const XOR_KEY_LENGTH: usize = 32;

#[cfg(target_os = "linux")]
const LINUX_KEYRING_BACKEND_ENV_VAR: &str = "QUARK_QUICK_ACCESS_LINUX_KEYRING";

#[cfg(target_os = "linux")]
enum LinuxKeyringBackend {
    Dbus,
    Kernel,
}

#[cfg(target_os = "linux")]
impl LinuxKeyringBackend {
    fn from_env() -> Self {
        match std::env::var(LINUX_KEYRING_BACKEND_ENV_VAR) {
            Ok(val) => match val.to_ascii_lowercase().as_str() {
                "dbus" => Self::Dbus,
                "kernel" => Self::Kernel,
                other => {
                    log::warn!(
                        "Linux keyring: unknown value '{other}' for {LINUX_KEYRING_BACKEND_ENV_VAR}, \
                    falling back to D-Bus backend. Valid values are: dbus, kernel"
                    );
                    Self::Dbus
                }
            },
            Err(_) => Self::Dbus,
        }
    }
}

#[cfg(target_os = "linux")]
fn init_linux_store() -> Result<()> {
    match LinuxKeyringBackend::from_env() {
        LinuxKeyringBackend::Dbus => {
            log::info!(
                "Linux keyring: using D-Bus backend (set {LINUX_KEYRING_BACKEND_ENV_VAR}=kernel to use kernel keyutils)"
            );
            let store = zbus_secret_service_keyring_store::Store::new().map_err(|e| {
                anyhow::anyhow!(
                    "Linux keyring: D-Bus secret service is unavailable or locked. \
                    Make sure your desktop session is unlocked and the Secret Service \
                    (e.g. GNOME Keyring) is running: {e}"
                )
            })?;
            keyring_core::set_default_store(store);
            log::info!("Linux keyring: using zbus secret services (persistent)");
        }
        LinuxKeyringBackend::Kernel => {
            let store = linux_keyutils_keyring_store::Store::new()
                .map_err(|e| anyhow::anyhow!("Failed to initialize kernel keyutils store: {e}"))?;
            keyring_core::set_default_store(store);
            log::info!("Linux keyring: using kernel keyutils (cleared on reboot)");
        }
    }

    Ok(())
}

fn init_keyring_store() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let store = apple_native_keyring_store::keychain::Store::new()
            .map_err(|e| anyhow::anyhow!("Failed to initialize macOS keychain store: {e}"))?;
        keyring_core::set_default_store(store);
    }

    #[cfg(target_os = "windows")]
    {
        let store = windows_native_keyring_store::Store::new()
            .map_err(|e| anyhow::anyhow!("Failed to initialize Windows keyring store: {e}"))?;
        keyring_core::set_default_store(store);
    }

    #[cfg(target_os = "linux")]
    init_linux_store()?;

    Ok(())
}

pub struct KeyringKeyProvider {
    key: RwLock<Option<Vec<u8>>>,
    xor_key: Vec<u8>,
    base_dir: PathBuf,
}

impl KeyringKeyProvider {
    pub fn new(base_dir: PathBuf) -> Result<Self> {
        init_keyring_store()?;
        let xor_key = pass::domain::crypto::random_bytes(XOR_KEY_LENGTH);
        Ok(Self {
            key: RwLock::new(None),
            xor_key,
            base_dir,
        })
    }

    fn session_exists(&self) -> bool {
        let session_path = self.base_dir.join(SESSION_FILE_NAME);
        session_path.exists() && session_path.is_file()
    }

    // Returns true if any local state that was encrypted with the stored key exists.
    // This is broader than `session_exists` because the database is created before
    // session.json is written. If the process is killed between those two steps, the
    // database exists without a session file. On the next start, if the keyring key is
    // also gone (e.g. Linux reboot with kernel keyring), we must not generate a new key
    // and try to open the existing database with it, as that would cause an HMAC failure.
    fn local_data_exists(&self) -> bool {
        self.session_exists() || self.base_dir.join(DATABASE_NAME).is_file()
    }

    // Creates a session-scoped credential name: `quark-local-key:{sha256(abs(base_dir))}`.
    fn credential_name(&self) -> String {
        let canonical = self
            .base_dir
            .canonicalize()
            .unwrap_or_else(|_| self.base_dir.clone());
        let hash = Sha256::digest(canonical.to_string_lossy().as_bytes());
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        format!("{KEYRING_CREDENTIAL_NAME}:{hex}")
    }

    fn build_entry_named(name: &str) -> Result<Entry> {
        Entry::new(KEYRING_SERVICE_NAME, name)
            .map_err(|e| anyhow::anyhow!("Error accessing credential [name={name}]: {e:?}"))
    }

    fn build_entry(&self) -> Result<Entry> {
        Self::build_entry_named(&self.credential_name())
    }

    // Returns a short fingerprint of `key` for logging: `{first4}…{last4}` of its SHA-256 hex.
    fn key_fingerprint(key: &[u8]) -> String {
        let hash: String = Sha256::digest(key)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("{}...{}", &hash[..4], &hash[hash.len() - 4..])
    }

    fn decode_key(raw: Vec<u8>) -> Vec<u8> {
        if let Ok(s) = std::str::from_utf8(&raw)
            && let Ok(decoded) = URL_SAFE_NO_PAD.decode(s.trim())
        {
            log::debug!(
                "Key decoded from base64 (fingerprint: {})",
                Self::key_fingerprint(&decoded)
            );
            return decoded;
        }

        // If `raw` is not valid base64, returns it as-is, for backwards compatibility with keys
        // stored as raw bytes.
        log::debug!(
            "Key is not base64-encoded, using raw bytes (fingerprint: {})",
            Self::key_fingerprint(&raw)
        );
        raw
    }

    fn handle_keyring_error(e: KeyringError) -> Result<Vec<u8>> {
        match e {
            KeyringError::PlatformFailure(ref err) => {
                let as_str = err.to_string();
                if as_str.contains("User canceled the operation") {
                    Err(KeyringKeyError::AccessDenied.into())
                } else {
                    Err(anyhow::anyhow!(
                        "Error accessing credential on keyring: {e:?}"
                    ))
                }
            }
            _ => Err(anyhow::anyhow!(
                "Error accessing credential on keyring: {e:?}"
            )),
        }
    }

    async fn get_local_key(&self) -> Result<Vec<u8>> {
        let credential_name = self.credential_name();
        log::debug!("Looking up keyring credential [name={credential_name}]");
        let entry = self.build_entry()?;

        match entry.get_secret() {
            Ok(raw) => {
                log::debug!("Credential found under session-scoped name [name={credential_name}]");
                Ok(Self::decode_key(raw))
            }
            Err(KeyringError::NoEntry) => {
                log::debug!("Credential not found under session-scoped name");
                self.create_local_key(entry).await
            }
            Err(e) => Self::handle_keyring_error(e),
        }
    }

    // Called when the session-scoped entry is missing.
    // Creates a fresh key, unless local data encrypted with the missing key still exists.
    async fn create_local_key(&self, entry: Entry) -> Result<Vec<u8>> {
        if self.local_data_exists() {
            log::error!("Error: Local encryption key not found but local data exists.");
            Err(KeyringKeyError::KeyMissingWithLocalData.into())
        } else {
            log::info!("Credential not found in Keyring. Creating one");
            let key = pass::domain::crypto::generate_encryption_key();
            log::debug!(
                "Generated new local key (fingerprint: {})",
                Self::key_fingerprint(&key)
            );
            let encoded = URL_SAFE_NO_PAD.encode(&key);
            entry
                .set_secret(encoded.as_bytes())
                .map_err(|e| anyhow::anyhow!("Error accessing keyring: {e}"))?;
            log::info!("Stored credential into keyring");
            Ok(key)
        }
    }
}

#[async_trait::async_trait]
impl LocalKeyProvider for KeyringKeyProvider {
    async fn get_key(&self) -> Result<LocalKey> {
        let key_guard = self.key.read().await;
        if let Some(key) = &*key_guard {
            log::debug!("Local key served from in-memory cache");
            Ok(LocalKey::new(xor_key_multibyte(key, &self.xor_key)))
        } else {
            drop(key_guard);
            let mut write_key_guard = self.key.write().await;
            if let Some(key) = &*write_key_guard {
                log::debug!("Local key served from in-memory cache (acquired after write lock)");
                return Ok(LocalKey::new(xor_key_multibyte(key, &self.xor_key)));
            }

            log::debug!("Local key not in cache, fetching from keyring");
            let key = self
                .get_local_key()
                .await
                .context("Could not get local key from keyring")?;

            log::debug!(
                "Local key loaded from keyring (fingerprint: {})",
                Self::key_fingerprint(&key)
            );
            let xored_key = xor_key_multibyte(&key, &self.xor_key);
            *write_key_guard = Some(xored_key);
            Ok(LocalKey::new(key))
        }
    }

    async fn remove_key(&self) -> Result<()> {
        let credential_name = self.credential_name();
        log::debug!("Removing keyring credential [name={credential_name}]");

        // Remove session-scoped entry.
        let entry = self.build_entry()?;
        if let Err(e) = entry.delete_credential()
            && !matches!(e, KeyringError::NoEntry)
        {
            return Err(anyhow::anyhow!("Error deleting credential: {e:?}"));
        }
        log::debug!("Session-scoped keyring credential removed [name={credential_name}]");

        Ok(())
    }
}
