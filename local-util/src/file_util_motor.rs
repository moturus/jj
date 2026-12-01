// Copyright 2026 The Jujutsu Authors
// SPDX-License-Identifier: Apache-2.0

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd as _;
use std::path::Path;

use moto_rt::fs::PERM_EXEC;
use moto_rt::fs::{self};

pub use super::fallback::BadOsStrEncoding;
pub use super::fallback::os_str_from_bytes;
pub use super::fallback::os_str_to_bytes;

fn io_error(err: moto_rt::Error) -> io::Error {
    let code: moto_rt::ErrorCode = err.into();
    io::Error::from_raw_os_error(code.into())
}

fn path_str(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

pub type FileIdentity = u128;

pub fn file_identity_from_symlink_path(path: &Path) -> io::Result<FileIdentity> {
    Ok(fs::stat(path_str(path)?).map_err(io_error)?.entry_id)
}

pub fn file_identity_from_file(file: File) -> io::Result<FileIdentity> {
    Ok(fs::get_file_attr(file.as_raw_fd())
        .map_err(io_error)?
        .entry_id)
}

/// Read the executable permission from Motor's native file attributes.
pub fn is_executable(path: &Path) -> io::Result<bool> {
    Ok(fs::stat(path_str(path)?).map_err(io_error)?.perm & PERM_EXEC != 0)
}

/// Set only the executable permission, preserving read and write access.
pub fn set_executable(path: &Path, executable: bool) -> io::Result<()> {
    let path = path_str(path)?;
    let perm = fs::stat(path).map_err(io_error)?.perm;
    let new_perm = if executable {
        perm | PERM_EXEC
    } else {
        perm & !PERM_EXEC
    };
    if new_perm != perm {
        fs::set_perm(path, new_perm).map_err(io_error)?;
    }
    Ok(())
}

/// Probe executable permissions on the workspace filesystem.
pub fn check_executable_bit_support(path: impl AsRef<Path>) -> io::Result<bool> {
    let file = tempfile::NamedTempFile::new_in(path)?;
    let changed = !is_executable(file.path())?;
    match set_executable(file.path(), changed) {
        Ok(()) => Ok(is_executable(file.path())? == changed),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => Ok(false),
        Err(err) => Err(err),
    }
}

/// Motor workspaces use jj's regular-file representation of Git symlinks.
pub fn check_symlink_support() -> io::Result<bool> {
    Ok(false)
}

/// Motor filesystems have no symbolic links.
pub fn symlink_file(_: impl AsRef<Path>, _: impl AsRef<Path>) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
pub use symlink_file as symlink_dir;
