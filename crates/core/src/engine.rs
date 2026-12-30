//! Owns the data folder: opens the index, keeps a second copy of the app out, and resets.

use crate::error::{Error, ErrorCode, Result};
use crate::index::Index;
use crate::log::{Event, Log};
use crate::opening::Launcher;
use crate::platform;
use crate::policy::SystemFolders;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub struct Engine {
    data: PathBuf,
    system: SystemFolders,
    log: Arc<Log>,
    /// Held for as long as the app runs.
    _only_copy: File,
    index: RwLock<Result<Index>>,
}

impl Engine {
    /// Opens or creates the index in `data`. A damaged index is not an error here: every use of it
    /// reports the problem, and `reset_index` can replace it.
    pub fn open(data: &Path, system: SystemFolders) -> Result<Self> {
        let logs = data.join("logs");
        platform::create_private_folder(&logs)?;
        // One true path, so that the index's own folder is recognised during a scan.
        let data = PathBuf::from(platform::display_path(&fs::canonicalize(data)?));
        let only_copy = File::create(data.join("index.lock"))?;
        only_copy.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                Error::new(ErrorCode::AlreadyRunning, "Nearfold is already open.")
            }
            TryLockError::Error(error) => error.into(),
        })?;
        let log = Arc::new(Log::new(data.join("logs").join("nearfold.log")));
        let index = open_index(&data, &system, &log);
        Ok(Self {
            data,
            system,
            log,
            _only_copy: only_copy,
            index: RwLock::new(index),
        })
    }

    /// Runs `action` with the index, or explains why there is none.
    pub fn with<T>(&self, action: impl FnOnce(&Index) -> Result<T>) -> Result<T> {
        let index = self
            .index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = index.as_ref().map_err(Error::clone).and_then(action);
        if let Err(error) = &result
            && matches!(error.code, ErrorCode::Internal | ErrorCode::IndexDamaged)
        {
            self.log.write(Event::Failed { code: error.code });
        }
        result
    }

    /// Opens a file with its usual app. Refuses programs, scripts and anything that has changed place.
    pub fn open_file(&self, id: i64, launcher: &dyn Launcher) -> Result<()> {
        // The index is free again before the system is asked, because the system may take its time.
        self.with(|index| index.place_of(id))?.open(launcher)
    }

    /// Selects a file in the system's file manager. Works for every type.
    pub fn reveal_file(&self, id: i64, launcher: &dyn Launcher) -> Result<()> {
        self.with(|index| index.place_of(id))?.reveal(launcher)
    }

    /// Deletes the index and starts an empty one. Removes only Nearfold's own index files; the
    /// folders that were scanned are not touched.
    pub fn reset_index(&self, confirmed: bool) -> Result<()> {
        if !confirmed {
            return Err(Error::invalid("Deleting the index must be confirmed."));
        }
        let mut index = self
            .index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = index.as_ref()
            && error.code == ErrorCode::IndexTooNew
        {
            return Err(error.clone());
        }
        // Dropping it stops a running scan and closes every connection.
        *index = Err(Error::new(
            ErrorCode::Unavailable,
            "The index is being deleted.",
        ));
        let removed = ["index.db-wal", "index.db-shm", "index.db"]
            .iter()
            .try_for_each(|name| match fs::remove_file(self.data.join(name)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            });
        if removed.is_ok() {
            self.log.write(Event::IndexDeleted);
        }
        *index = open_index(&self.data, &self.system, &self.log);
        removed.map_err(|_| {
            Error::new(
                ErrorCode::Unavailable,
                "The index could not be deleted because another program is using it.",
            )
        })?;
        index.as_ref().map(|_| ()).map_err(Error::clone)
    }
}

fn open_index(data: &Path, system: &SystemFolders, log: &Arc<Log>) -> Result<Index> {
    let index = Index::open(data, system.clone(), Arc::clone(log));
    if let Err(error) = &index {
        log.write(Event::Failed { code: error.code });
    }
    index
}
