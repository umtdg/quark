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
 *  - pass-cli/src/auth/terminal_event_handler.rs
 *
 *  Changes: reports to the Tauri window and the log instead of the terminal, and
 *  opens the sign-in page in the browser.
 */

use anyhow::Result;
use pass::auth::AuthEventHandler;
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_opener::OpenerExt;

pub struct AppEventHandler<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> AppEventHandler<R> {
    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }
}

#[async_trait::async_trait]
impl<R: Runtime> AuthEventHandler for AppEventHandler<R> {
    async fn on_web_login_url_generated(&self, url: &str) -> Result<()> {
        log::info!("Opening the Proton sign-in page in the browser");
        if let Err(err) = self.app.opener().open_url(url, None::<&str>) {
            log::warn!("Could not open the browser: {err}");
        }

        self.app.emit("login-url", url)?;
        Ok(())
    }

    async fn on_poll_progress(&self, attempt: u32, max_attempts: u32) -> Result<()> {
        log::debug!("Waiting for the browser sign-in ({attempt}/{max_attempts})");
        Ok(())
    }

    async fn on_web_auth_succeeded(&self) -> Result<()> {
        log::info!("Web authentication succeeded");
        Ok(())
    }

    async fn on_auth_success(&self, message: &str) -> Result<()> {
        log::info!("{message}");
        Ok(())
    }

    async fn on_extra_password_required(&self) -> Result<()> {
        log::info!("Account needs Pass extra password");
        Ok(())
    }

    async fn on_info(&self, message: &str) -> Result<()> {
        // the library reports the account's email address here
        log::debug!("{message}");
        Ok(())
    }

    async fn on_warning(&self, message: &str) -> Result<()> {
        log::warn!("{message}");
        Ok(())
    }

    async fn on_error(&self, message: &str) -> Result<()> {
        log::error!("{message}");
        Ok(())
    }
}
