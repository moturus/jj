// Copyright 2026 The Jujutsu Authors
// SPDX-License-Identifier: Apache-2.0

use std::fs::File;
use std::fs::TryLockError;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use super::FileLockError;

/// Closing the descriptor releases the advisory lock, also on process exit.
///
/// The lock file stays in place. Motor frees an unlinked file at once, so a
/// waiter that was then granted the lock would hold a stale descriptor.
pub struct FileLock {
    _file: File,
}

impl FileLock {
    pub fn lock(path: PathBuf) -> Result<Self, FileLockError> {
        Ok(Self::acquire(path, true)?.expect("blocking acquisition returns a lock"))
    }

    pub fn try_lock(path: PathBuf) -> Result<Option<Self>, FileLockError> {
        Self::acquire(path, false)
    }

    fn acquire(path: PathBuf, blocking: bool) -> Result<Option<Self>, FileLockError> {
        match open_locked(&path, blocking) {
            Ok(file) => Ok(file.map(|file| Self { _file: file })),
            Err(err) => Err(FileLockError {
                path,
                message: "Failed to acquire file lock",
                err,
            }),
        }
    }
}

fn open_locked(path: &Path, blocking: bool) -> io::Result<Option<File>> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    if blocking {
        file.lock()?;
        return Ok(Some(file));
    }
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(err)) => Err(err),
    }
}
