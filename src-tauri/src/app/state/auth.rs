use std::path::PathBuf;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use pass::auth::{AuthEventHandler, CredentialProvider};
use pass::{AnyhowErrorExt, SessionLockState};
use serde::Serialize;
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
use crate::proton::error::is_unreachable;
use crate::proton::features::SessionInvalidatedCallback;
use crate::proton::storage::{prepare_session_dir, remove_local_data};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessState {
    LoggedOut,
    PinRequired,
    Locked,
    Unlocked,
}

impl From<LockStatus> for AccessState {
    fn from(value: LockStatus) -> Self {
        match value {
            LockStatus::PinRequired => AccessState::PinRequired,
            LockStatus::Locked => AccessState::Locked,
            LockStatus::Unlocked => AccessState::Unlocked,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockStatus {
    PinRequired,
    Locked,
    Unlocked,
}

enum AuthStatus {
    Unavailable,
    LoggedOut {
        context: Arc<AuthContext>,
    },
    LoggingIn {
        context: Arc<AuthContext>,
        abort_handle: AbortHandle,
    },
    LoggedIn {
        context: Arc<AuthContext>,
        pass_client: Box<QuarkPassClient>,
        lock_status: LockStatus,
    },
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
        Ok(matches!(*self.read_status()?, AuthStatus::LoggedIn { .. }))
    }

    pub fn access_state(&self) -> Result<AccessState> {
        Ok(match &*self.read_status()? {
            AuthStatus::LoggedIn { lock_status, .. } => (*lock_status).into(),
            _ => AccessState::LoggedOut,
        })
    }

    pub fn is_unlocked(&self) -> Result<bool> {
        Ok(self.access_state()? == AccessState::Unlocked)
    }

    /// The client to access the items with, only while unlocked
    pub fn pass_client(&self) -> Result<QuarkPassClient> {
        match &*self.read_status()? {
            AuthStatus::LoggedIn {
                pass_client,
                lock_status: LockStatus::Unlocked,
                ..
            } => Ok(pass_client.as_ref().clone()),
            AuthStatus::LoggedIn { .. } => Err(Error::Locked),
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
                AuthStatus::LoggedOut { context } => context.clone(),
                AuthStatus::LoggedIn { .. } => return Ok(()),
                AuthStatus::LoggingIn { .. } => return Err(Error::LoginInProgress),
                AuthStatus::Unavailable => return Err(Error::NotLoggedIn),
            };

            self.extra_password.reset()?;
            let task = tokio::spawn(context.clone().login());
            self.set_status(AuthStatus::LoggingIn {
                context: context.clone(),
                abort_handle: task.abort_handle(),
            })?;

            (context, task)
        };

        let result = task.await;

        let _transition_guard = self.status_transition_lock.lock().await;
        let err = match result {
            Ok(Ok(pass_client)) => {
                log::info!("Logged in");
                self.set_status(AuthStatus::LoggedIn {
                    context,
                    pass_client: Box::new(pass_client),
                    lock_status: LockStatus::PinRequired,
                })?;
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
        if let AuthStatus::LoggingIn { abort_handle, .. } = &*self.read_status()? {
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
            AuthStatus::LoggedIn { context, .. } => context.clone(),
            AuthStatus::LoggingIn { .. } => return Err(Error::LoginInProgress),
            AuthStatus::LoggedOut { .. } | AuthStatus::Unavailable => {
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
            AuthStatus::LoggedIn { context, .. } => context.clone(),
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
            AuthStatus::LoggedOut { context }
            | AuthStatus::LoggingIn { context, .. }
            | AuthStatus::LoggedIn { context, .. } => context.clone(),
            AuthStatus::Unavailable => return Ok(()),
        };

        context.flush_store().await;

        Ok(())
    }

    /// Registers `pin` with Proton as the session's lock, which locks the session after
    /// `lock_timeout` without requests
    pub async fn create_pin(&self, pin: &str, lock_timeout: Duration) -> Result<()> {
        let _transition_guard = self.status_transition_lock.lock().await;
        let (context, pass_client) = match &*self.read_status()? {
            AuthStatus::LoggedIn {
                context,
                pass_client,
                lock_status: LockStatus::PinRequired,
            } => (context.clone(), pass_client.as_ref().clone()),
            AuthStatus::LoggedIn { .. } => return Err(Error::PinAlreadyCreated),
            _ => return Err(Error::NotLoggedIn),
        };

        let lock_timeout = lock_timeout_secs(lock_timeout);
        if let Err(err) = pass_client.lock_session(pin, lock_timeout).await {
            // e.g. a lock that was created, but not saved before quark quit
            if let Ok(server_state) = pass_client.get_session_lock_state().await
                && server_state.has_lock()
            {
                log::warn!("The session already has a lock");
                self.set_lock_status(LockStatus::Locked)?;
                return Err(Error::PinAlreadyCreated);
            }

            return Err(request_error(err));
        }

        log::info!("Created the session lock");
        if let Err(err) = context.save_lock_timeout(Some(lock_timeout)).await {
            log::warn!("{err:#}");
        }

        self.set_lock_status(LockStatus::Unlocked)?;
        spawn_event_sync(pass_client);

        Ok(())
    }

    /// Locks right away, without waiting for Proton. Returns whether it was unlocked.
    pub fn lock(&self) -> Result<bool> {
        match &mut *self.write_status()? {
            AuthStatus::LoggedIn {
                lock_status: lock_status @ LockStatus::Unlocked,
                ..
            } => {
                *lock_status = LockStatus::Locked;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Locks the session on Proton's side, unless it was unlocked again meanwhile
    pub async fn lock_proton(&self) -> Result<()> {
        let _transition_guard = self.status_transition_lock.lock().await;
        let pass_client = match &*self.read_status()? {
            AuthStatus::LoggedIn {
                pass_client,
                lock_status: LockStatus::Locked,
                ..
            } => pass_client.as_ref().clone(),
            _ => return Ok(()),
        };

        pass_client.clear_cache().await;
        pass_client
            .force_lock_session()
            .await
            .map_err(request_error)
    }

    /// Unlocks with the PIN, which Proton verifies. Signs out if Proton ended the session,
    /// which it does after too many incorrect PINs.
    ///
    /// The lock is recreated if its lock time is not `lock_timeout` anymore, e.g. after the
    /// configuration changed.
    pub async fn unlock(&self, pin: &str, lock_timeout: Duration) -> Result<()> {
        let _transition_guard = self.status_transition_lock.lock().await;
        let (context, pass_client) = match &*self.read_status()? {
            AuthStatus::LoggedIn {
                context,
                pass_client,
                lock_status,
            } => match lock_status {
                LockStatus::Locked => (context.clone(), pass_client.as_ref().clone()),
                LockStatus::Unlocked => return Ok(()),
                LockStatus::PinRequired => return Err(Error::PinRequired),
            },
            _ => return Err(Error::NotLoggedIn),
        };

        // Proton isn't locked after a restart within the lock time for example, and it
        // would not verify the PIN then
        match pass_client
            .get_session_lock_state()
            .await
            .map_err(request_error)?
        {
            SessionLockState::Locked => {}
            SessionLockState::Unlocked { .. } => pass_client
                .force_lock_session()
                .await
                .map_err(request_error)?,
            SessionLockState::NoLock => {
                log::warn!("The session has no lock anymore");
                if let Err(err) = context.save_lock_timeout(None).await {
                    log::warn!("{err:#}");
                }
                self.set_lock_status(LockStatus::PinRequired)?;
                return Err(Error::PinRequired);
            }
        }

        if let Err(err) = pass_client.unlock_session(pin).await {
            return self.fail_unlock(context, err).await;
        }

        log::info!("Unlocked the session");

        let lock_status = update_lock_timeout(&context, &pass_client, pin, lock_timeout).await;
        self.set_lock_status(lock_status)?;
        if lock_status == LockStatus::Unlocked {
            spawn_event_sync(pass_client);
        }

        Ok(())
    }

    /// Updates the lock from Proton's, e.g. when Proton locked the session after its lock
    /// time. While unlocked, checking also restarts the lock time on Proton's side.
    ///
    /// Returns the new lock status if it changed.
    pub async fn check_lock(&self) -> Result<Option<LockStatus>> {
        let (context, pass_client, checked_status) = match &*self.read_status()? {
            AuthStatus::LoggedIn {
                context,
                pass_client,
                lock_status,
            } => (context.clone(), pass_client.as_ref().clone(), *lock_status),
            _ => return Ok(None),
        };

        let server_state = pass_client
            .get_session_lock_state()
            .await
            .map_err(request_error)?;

        let _transition_guard = self.status_transition_lock.lock().await;
        match &*self.read_status()? {
            AuthStatus::LoggedIn {
                context: current,
                lock_status,
                ..
            } if Arc::ptr_eq(current, &context) && *lock_status == checked_status => {}
            // changed while waiting for Proton, so the check is outdated
            _ => return Ok(None),
        }

        let lock_timeout = match server_state {
            SessionLockState::NoLock => None,
            SessionLockState::Unlocked {
                unlocked_secs: Some(secs),
            } => Some(secs),
            _ => context.lock_timeout(),
        };
        if lock_timeout != context.lock_timeout()
            && let Err(err) = context.save_lock_timeout(lock_timeout).await
        {
            log::warn!("{err:#}");
        }

        let lock_status = match (checked_status, server_state) {
            (_, SessionLockState::NoLock) => LockStatus::PinRequired,
            (LockStatus::PinRequired, _) => LockStatus::Locked,
            (LockStatus::Unlocked, SessionLockState::Locked) => LockStatus::Locked,
            (lock_status, _) => lock_status,
        };
        if lock_status == checked_status {
            return Ok(None);
        }

        log::warn!("Proton reports the session lock as {server_state:?}, we have {lock_status:?}");
        self.set_lock_status(lock_status)?;

        Ok(Some(lock_status))
    }

    async fn fail_unlock(&self, context: Arc<AuthContext>, err: anyhow::Error) -> Result<()> {
        // Proton ends the session after too many incorrect PINs
        if err.is_session_invalidated() || !context.has_session().await {
            log::warn!("Proton ended the session while unlocking: {err:#}");
            self.reset_locked(context, false).await?;

            return Err(Error::TooManyPinAttempts);
        }

        if is_unreachable(&err) {
            return Err(Error::ProtonUnreachable(err));
        }

        log::warn!("Could not unlock: {err:#}");
        Err(Error::IncorrectPin)
    }

    async fn restore_locked(&self) -> Result<()> {
        let status = match self.open().await {
            Ok(status) => status,
            Err(err) => {
                self.set_status(AuthStatus::Unavailable)?;
                return Err(err);
            }
        };

        self.set_status(status)
    }

    async fn open(&self) -> Result<AuthStatus> {
        let context = self.open_context().await?;

        match context.saved_session().await? {
            SavedSession::None => Ok(AuthStatus::LoggedOut { context }),
            SavedSession::Valid(pass_client) => {
                // always starts locked, to need the PIN after a restart
                let lock_status = match context.lock_timeout() {
                    Some(_) => LockStatus::Locked,
                    None => LockStatus::PinRequired,
                };

                Ok(AuthStatus::LoggedIn {
                    context,
                    pass_client,
                    lock_status,
                })
            }
            SavedSession::Incomplete => {
                log::warn!("Removing the incomplete session");
                context.discard(true).await;

                Ok(AuthStatus::LoggedOut {
                    context: self.open_context().await?,
                })
            }
            SavedSession::Ended => {
                log::warn!("Removing the local data of the ended session");
                context.discard(false).await;

                Ok(AuthStatus::LoggedOut {
                    context: self.open_context().await?,
                })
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

    fn write_status(&self) -> Result<RwLockWriteGuard<'_, AuthStatus>> {
        log::trace!("Waiting auth status for write");
        self.status
            .write()
            .map_err(|_| Error::TryLock("auth status".into()))
    }

    fn set_status(&self, status: AuthStatus) -> Result<()> {
        *self.write_status()? = status;

        Ok(())
    }

    fn set_lock_status(&self, new_status: LockStatus) -> Result<()> {
        if let AuthStatus::LoggedIn { lock_status, .. } = &mut *self.write_status()? {
            *lock_status = new_status;
        }

        Ok(())
    }
}

/// Recreates the lock if its lock time is not `lock_timeout` anymore. Returns the lock status
/// to continue with.
async fn update_lock_timeout(
    context: &AuthContext,
    pass_client: &QuarkPassClient,
    pin: &str,
    lock_timeout: Duration,
) -> LockStatus {
    let lock_timeout = lock_timeout_secs(lock_timeout);
    if context.lock_timeout() == Some(lock_timeout) {
        return LockStatus::Unlocked;
    }

    log::info!("Changing the lock time of the session to {lock_timeout}s");
    if let Err(err) = pass_client.remove_session_lock(pin).await {
        log::warn!("Could not remove the session lock to change its lock time: {err:#}");
        return LockStatus::Unlocked;
    }

    if let Err(err) = pass_client.lock_session(pin, lock_timeout).await {
        log::error!("Could not recreate the session lock, a new PIN is required: {err:#}");
        if let Err(err) = context.save_lock_timeout(None).await {
            log::warn!("{err:#}");
        }

        return LockStatus::PinRequired;
    }

    if let Err(err) = context.save_lock_timeout(Some(lock_timeout)).await {
        log::warn!("{err:#}");
    }

    LockStatus::Unlocked
}

fn lock_timeout_secs(lock_timeout: Duration) -> u32 {
    u32::try_from(lock_timeout.as_secs()).unwrap_or(u32::MAX)
}

fn request_error(err: anyhow::Error) -> Error {
    if err.is_session_invalidated() {
        Error::SessionEnded
    } else if is_unreachable(&err) {
        Error::ProtonUnreachable(err)
    } else {
        Error::Pass(err)
    }
}

fn spawn_event_sync(pass_client: QuarkPassClient) {
    tauri::async_runtime::spawn(async move {
        pass::bootstrap_event_sync(&pass_client).await;
    });
}
