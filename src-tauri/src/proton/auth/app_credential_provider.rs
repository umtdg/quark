use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{anyhow, bail};
use pass::auth::CredentialProvider;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::oneshot;

use crate::app::QuarkAppExt;
use crate::error::{Error, Result};

/// Hands the extra password typed in the window to the login waiting for it
#[derive(Default)]
pub struct ExtraPasswordPrompt {
    sender: Mutex<Option<oneshot::Sender<String>>>,
    requested: AtomicBool,
}

impl ExtraPasswordPrompt {
    pub fn reset(&self) -> Result<()> {
        self.sender()?.take();
        self.requested.store(false, Ordering::SeqCst);

        Ok(())
    }

    pub fn submit(&self, password: String) -> Result<()> {
        let sender = self
            .sender()?
            .take()
            .ok_or(Error::ExtraPasswordNotRequested)?;

        sender
            .send(password)
            .map_err(|_| Error::ExtraPasswordNotRequested)
    }

    /// Returns whether the password was requested before, i.e. the previous one was incorrect
    fn request(&self, sender: oneshot::Sender<String>) -> Result<bool> {
        self.sender()?.replace(sender);

        Ok(self.requested.swap(true, Ordering::SeqCst))
    }

    fn sender(&self) -> Result<MutexGuard<'_, Option<oneshot::Sender<String>>>> {
        log::trace!("Waiting extra password sender for lock");
        self.sender
            .lock()
            .map_err(|_| Error::TryLock("extra password sender".into()))
    }
}

#[derive(Clone, Serialize)]
struct ExtraPasswordRequest {
    incorrect: bool,
}

pub struct AppCredentialProvider<R: Runtime> {
    app: AppHandle<R>,
    prompt: Arc<ExtraPasswordPrompt>,
}

impl<R: Runtime> AppCredentialProvider<R> {
    pub fn new(app: AppHandle<R>, prompt: Arc<ExtraPasswordPrompt>) -> Self {
        Self { app, prompt }
    }
}

#[async_trait::async_trait]
impl<R: Runtime> CredentialProvider for AppCredentialProvider<R> {
    async fn get_extra_password(&self) -> anyhow::Result<String> {
        let (sender, receiver) = oneshot::channel();
        let incorrect = self.prompt.request(sender)?;

        self.app
            .emit("login-extra-password", ExtraPasswordRequest { incorrect })?;
        self.app.show_window()?;

        receiver
            .await
            .map_err(|_| anyhow!("The extra password was not entered"))
    }

    async fn get_personal_access_token(&self) -> anyhow::Result<String> {
        bail!("Personal access token login is not supported")
    }
}
