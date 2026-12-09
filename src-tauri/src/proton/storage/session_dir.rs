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
 *  - pass-cli/src/utils.rs: `get_base_dir` and `validate_session_dir_permissions`
 *  - pass-cli/src/commands/logout.rs: `remove_local_data`
 *
 *  Changes: the session folder is inside the data folder of Quark, without an
 *  environment variable override; `remove_local_data` takes the folder and logs instead
 *  of printing.
 */

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::constants::SESSION_DIR_NAME;

pub fn prepare_session_dir(data_dir: &Path) -> Result<PathBuf> {
    // Reject symlinks in the data dir: recursive creation below would
    // otherwise happily traverse a symlinked parent.
    if data_dir.is_symlink() {
        anyhow::bail!(
            "Data directory is a symlink, refusing to use it: {}",
            data_dir.display()
        );
    }

    let session_dir = data_dir.join(SESSION_DIR_NAME);

    // Check if it already exists
    if let Ok(meta) = std::fs::symlink_metadata(&session_dir) {
        // Reject symlinks if it already existed
        if meta.file_type().is_symlink() {
            anyhow::bail!(
                "Session directory is a symlink, refusing to use it: {}",
                session_dir.display()
            );
        }

        if !meta.is_dir() {
            anyhow::bail!(
                "Session directory path is not a directory, refusing to use it: {}",
                session_dir.display()
            );
        }

        #[cfg(unix)]
        validate_session_dir_permissions(&session_dir, &meta)?;
    }

    // Create the directory if it doesn't exist, with owner-only permissions on Unix
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&session_dir)
            .context("Error creating session directory")?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(&session_dir).context("Error creating session directory")?;
    }

    // Return the canonicalized (absolute) path
    let session_dir_absolute =
        std::fs::canonicalize(&session_dir).context("Error getting absolute path")?;
    Ok(session_dir_absolute)
}

/// The session directory holds sensitive data and must be private to the owner:
/// no group or other access is allowed.
#[cfg(unix)]
fn validate_session_dir_permissions(session_dir: &Path, meta: &std::fs::Metadata) -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    if meta.mode() & 0o077 != 0 {
        anyhow::bail!(
            "Session directory is accessible by group or others: {}. Restrict it with 'chmod 700 {}'",
            session_dir.display(),
            session_dir.display()
        );
    }
    Ok(())
}

pub async fn remove_local_data(base_dir: &Path) -> Result<()> {
    if !base_dir.exists() {
        log::debug!("There was no local data to remove");
        return Ok(());
    }

    if base_dir.is_dir() {
        tokio::fs::remove_dir_all(base_dir)
            .await
            .context("Error deleting base dir")?;
        Ok(())
    } else {
        Err(anyhow!(
            "Base directory is not a directory: {}",
            base_dir.display()
        ))
    }
}
