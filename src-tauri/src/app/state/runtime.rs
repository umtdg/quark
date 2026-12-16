use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Runtime};
use tokio::task::JoinHandle;
use tokio::time::sleep;

use crate::app::QuarkAppExt;
use crate::error::{Error, Result};

/// Locks once the window has been hidden for the lock timeout
struct LockTimer {
    /// Wall-clock time, as the task's sleep doesn't count the time the system sleeps
    deadline: SystemTime,
    handle: tauri::async_runtime::JoinHandle<()>,
}

pub struct RuntimeState {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub clear_clipboard_handle: Mutex<Option<JoinHandle<()>>>,
    lock_timer: Mutex<Option<LockTimer>>,
}

impl RuntimeState {
    pub fn new(bundle_identifier: &str) -> Result<Self> {
        let data_dir = dirs::data_dir()
            .ok_or(Error::PlatformNotSupported)?
            .join(bundle_identifier);
        let config_dir = dirs::config_dir()
            .ok_or(Error::PlatformNotSupported)?
            .join(bundle_identifier);

        Ok(Self {
            data_dir,
            config_dir,
            clear_clipboard_handle: Mutex::new(None),
            lock_timer: Mutex::new(None),
        })
    }

    pub fn reset_clear_clipboard_handler<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        clear_interval: Duration,
    ) -> Result<()> {
        log::trace!("Waiting clear_clipboard_handle for lock");
        let mut handle = self
            .clear_clipboard_handle
            .lock()
            .map_err(|_| Error::TryLock("clear clipboard handle".into()))?;

        if let Some(handle) = handle.take() {
            log::debug!("Abort existing handler for clearing clipboard");
            handle.abort();
        }

        let app_clone = app.clone();
        *handle = Some(tokio::spawn(async move {
            sleep(clear_interval).await;
            if let Err(err) = app_clone.clear_clipboard() {
                log::error!("Failed to clear clipboard: {}", err);
            }
        }));

        Ok(())
    }

    /// Returns whether the clipboard was going to be cleared, i.e. still holds a copied value
    pub fn cancel_clear_clipboard_handler(&self) -> Result<bool> {
        log::trace!("Waiting clear_clipboard_handle for lock");
        let mut handle = self
            .clear_clipboard_handle
            .lock()
            .map_err(|_| Error::TryLock("clear clipboard handle".into()))?;

        Ok(match handle.take() {
            Some(handle) if !handle.is_finished() => {
                handle.abort();
                true
            }
            _ => false,
        })
    }

    /// Locks after `timeout`, unless stopped before. Keeps a running timer, so that the window
    /// hiding again doesn't postpone the lock. Returns whether the timer started.
    pub fn start_lock_timer<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        timeout: Duration,
    ) -> Result<bool> {
        let mut lock_timer = self.lock_timer()?;
        if lock_timer.is_some() {
            return Ok(false);
        }

        log::debug!(
            "Locking in {}s unless the window is shown",
            timeout.as_secs()
        );
        let app = app.clone();
        *lock_timer = Some(LockTimer {
            deadline: SystemTime::now() + timeout,
            handle: tauri::async_runtime::spawn(async move {
                sleep(timeout).await;
                if let Err(err) = app.lock() {
                    log::error!("Failed to lock: {err}");
                }
            }),
        });

        Ok(true)
    }

    /// Returns whether the lock timeout passed, even if the timer didn't fire yet because the
    /// system slept
    pub fn stop_lock_timer(&self) -> Result<bool> {
        let Some(lock_timer) = self.lock_timer()?.take() else {
            return Ok(false);
        };

        lock_timer.handle.abort();

        Ok(SystemTime::now() >= lock_timer.deadline)
    }

    fn lock_timer(&self) -> Result<MutexGuard<'_, Option<LockTimer>>> {
        log::trace!("Waiting lock_timer for lock");
        self.lock_timer
            .lock()
            .map_err(|_| Error::TryLock("lock timer".into()))
    }
}
