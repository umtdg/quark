use std::path::PathBuf;
use std::sync::{Arc, RwLock, RwLockReadGuard};

use pass::auth::{AuthEventHandler, CredentialProvider};
use tauri::{AppHandle, Runtime};
use tokio::{sync::Mutex as AsyncMutex, task::AbortHandle};

use crate::app::QuarkAppExt;
use crate::error::{Error, KeyringKeyError, Result};
use crate::proton::auth::{
    QuarkPassClient,
    app_credential_provider::{AppCredentialProvider, ExtraPasswordPrompt},
    app_event_handler::AppEventHandler,
    context::{AuthContext, SavedSession},
};
use crate::proton::features::SessionInvalidatedCallback;
use crate::proton::storage::{prepare_session_dir, remove_local_data};

enum AuthStatus {
    /// The local storage could not be opened, e.g. because the keyring is locked
    Unavailable,
    LoggedOut(Arc<AuthContext>),
    LoggingIn(Arc<AuthContext>, AbortHandle),
    LoggedIn(Arc<AuthContext>, Box<QuarkPassClient>),
}

pub struct AuthState {
    data_dir: PathBuf,
    event_handler: Arc<dyn AuthEventHandler>,
    credential_provider: Arc<dyn CredentialProvider>,
    session_invalidated_callback: SessionInvalidatedCallback,
    extra_password: Arc<ExtraPasswordPrompt>,
    status: RwLock<AuthStatus>,
    status_transition_lock: AsyncMutex<()>,
}

impl AuthState {
    pub fn new<R: Runtime>(app: &AppHandle<R>, data_dir: PathBuf) -> Self {
        let extra_password = Arc::new(ExtraPasswordPrompt::default());
        let session_app = app.clone();

        Self {
            data_dir,
            event_handler: Arc::new(AppEventHandler::new(app.clone())),
            credential_provider: Arc::new(AppCredentialProvider::new(
                app.clone(),
                extra_password.clone(),
            )),
            session_invalidated_callback: Arc::new(move || session_app.remove_ended_session()),
            extra_password,
            status: RwLock::new(AuthStatus::Unavailable),
            status_transition_lock: AsyncMutex::new(()),
        }
    }

    pub fn is_logged_in(&self) -> Result<bool> {
        Ok(matches!(*self.read_status()?, AuthStatus::LoggedIn(..)))
    }

    pub fn pass_client(&self) -> Result<QuarkPassClient> {
        match &*self.read_status()? {
            AuthStatus::LoggedIn(_, pass_client) => Ok(pass_client.as_ref().clone()),
            _ => Err(Error::NotLoggedIn),
        }
    }

    pub async fn restore(&self) -> Result<()> {
        let _transition_guard = self.status_transition_lock.lock().await;
        self.restore_locked().await
    }

    pub async fn login(&self) -> Result<()> {
        let (context, task) = {
            let _transition_guard = self.status_transition_lock.lock().await;
            if matches!(*self.read_status()?, AuthStatus::Unavailable) {
                self.restore_locked().await?;
            }

            let context = match &*self.read_status()? {
                AuthStatus::LoggedOut(context) => context.clone(),
                AuthStatus::LoggedIn(..) => return Ok(()),
                AuthStatus::LoggingIn(..) => return Err(Error::LoginInProgress),
                AuthStatus::Unavailable => return Err(Error::NotLoggedIn),
            };

            self.extra_password.reset()?;
            let task = tokio::spawn(context.clone().login());
            self.set_status(AuthStatus::LoggingIn(context.clone(), task.abort_handle()))?;

            (context, task)
        };

        let result = task.await;

        let _transition_guard = self.status_transition_lock.lock().await;
        let err = match result {
            Ok(Ok(pass_client)) => {
                log::info!("Logged in");
                self.set_status(AuthStatus::LoggedIn(context, Box::new(pass_client)))?;
                return Ok(());
            }
            Ok(Err(err)) => Error::Pass(err),
            Err(err) if err.is_cancelled() => Error::LoginCancelled,
            Err(err) => Error::Pass(err.into()),
        };

        log::warn!("Login did not finish: {err}");
        if let Err(reset_err) = self.reset_locked(context, true).await {
            log::error!("Could not open the local storage again after the login: {reset_err}");
        }

        Err(err)
    }

    pub fn cancel_login(&self) -> Result<()> {
        if let AuthStatus::LoggingIn(_, abort_handle) = &*self.read_status()? {
            log::info!("Cancelling the login");
            abort_handle.abort();
        }

        Ok(())
    }

    pub fn submit_extra_password(&self, password: String) -> Result<()> {
        self.extra_password.submit(password)
    }

    pub async fn logout(&self) -> Result<()> {
        let _transition_guard = self.status_transition_lock.lock().await;
        if matches!(*self.read_status()?, AuthStatus::Unavailable) {
            self.restore_locked().await?;
        }

        let context = match &*self.read_status()? {
            AuthStatus::LoggedIn(context, _) => context.clone(),
            AuthStatus::LoggingIn(..) => return Err(Error::LoginInProgress),
            AuthStatus::LoggedOut(_) | AuthStatus::Unavailable => {
                log::info!("Already logged out");
                return Ok(());
            }
        };

        log::info!("Logging out");
        self.reset_locked(context, true).await
    }

    pub async fn remove_ended_session(&self) -> Result<bool> {
        let _transition_guard = self.status_transition_lock.lock().await;
        let context = match &*self.read_status()? {
            AuthStatus::LoggedIn(context, _) => context.clone(),
            _ => return Ok(false),
        };

        if context.has_session().await {
            return Ok(false);
        }

        log::warn!("Removing the session that Proton ended");
        self.reset_locked(context, false).await?;

        Ok(true)
    }

    pub async fn flush(&self) -> Result<()> {
        let context = match &*self.read_status()? {
            AuthStatus::LoggedOut(context)
            | AuthStatus::LoggingIn(context, _)
            | AuthStatus::LoggedIn(context, _) => context.clone(),
            AuthStatus::Unavailable => return Ok(()),
        };

        context.flush_store().await;

        Ok(())
    }

    async fn restore_locked(&self) -> Result<()> {
        let status = match self.open().await {
            Ok(status) => status,
            Err(err) => {
                self.set_status(AuthStatus::Unavailable)?;
                return Err(err);
            }
        };

        if let AuthStatus::LoggedIn(_, pass_client) = &status {
            let pass_client = pass_client.as_ref().clone();
            tauri::async_runtime::spawn(async move {
                pass::bootstrap_event_sync(&pass_client).await;
            });
        }

        self.set_status(status)
    }

    async fn open(&self) -> Result<AuthStatus> {
        let context = self.open_context().await?;

        match context.saved_session().await? {
            SavedSession::None => Ok(AuthStatus::LoggedOut(context)),
            SavedSession::Valid(pass_client) => Ok(AuthStatus::LoggedIn(context, pass_client)),
            SavedSession::Incomplete => {
                log::warn!("Removing the incomplete session");
                context.discard(true).await;

                Ok(AuthStatus::LoggedOut(self.open_context().await?))
            }
            SavedSession::Ended => {
                log::warn!("Removing the local data of the ended session");
                context.discard(false).await;

                Ok(AuthStatus::LoggedOut(self.open_context().await?))
            }
        }
    }

    async fn open_context(&self) -> Result<Arc<AuthContext>> {
        let session_dir = prepare_session_dir(&self.data_dir)?;

        let context = match self.open_context_in(session_dir.clone()).await {
            Err(err)
                if matches!(
                    err.downcast_ref::<KeyringKeyError>(),
                    Some(KeyringKeyError::KeyMissingWithLocalData)
                ) =>
            {
                log::warn!("The local encryption key is missing, removing the data it encrypted");
                remove_local_data(&session_dir).await?;

                let session_dir = prepare_session_dir(&self.data_dir)?;
                self.open_context_in(session_dir).await?
            }
            result => result?,
        };

        Ok(Arc::new(context))
    }

    async fn open_context_in(&self, session_dir: PathBuf) -> anyhow::Result<AuthContext> {
        AuthContext::open(
            session_dir,
            self.event_handler.clone(),
            self.credential_provider.clone(),
            self.session_invalidated_callback.clone(),
        )
        .await
    }

    async fn reset_locked(
        &self,
        context: Arc<AuthContext>,
        end_remote_session: bool,
    ) -> Result<()> {
        // release the status' references so that discarding closes the database
        self.set_status(AuthStatus::Unavailable)?;
        context.discard(end_remote_session).await;

        self.restore_locked().await
    }

    fn read_status(&self) -> Result<RwLockReadGuard<'_, AuthStatus>> {
        log::trace!("Waiting auth status for read");
        self.status
            .read()
            .map_err(|_| Error::TryLock("auth status".into()))
    }

    fn set_status(&self, status: AuthStatus) -> Result<()> {
        log::trace!("Waiting auth status for write");
        let mut current = self
            .status
            .write()
            .map_err(|_| Error::TryLock("auth status".into()))?;

        *current = status;

        Ok(())
    }
}
