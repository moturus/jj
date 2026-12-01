use std::ffi::OsStr;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::Permissions;
use std::fs::{self};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;

fn io_error(err: moto_rt::Error) -> io::Error {
    let code: moto_rt::ErrorCode = err.into();
    io::Error::from_raw_os_error(code.into())
}

pub fn create_named(
    path: &Path,
    options: &mut OpenOptions,
    permissions: Option<&Permissions>,
) -> io::Result<File> {
    let file = options.read(true).write(true).create_new(true).open(path)?;
    if let Some(permissions) = permissions {
        if let Err(err) = file.set_permissions(permissions.clone()) {
            let _ = fs::remove_file(path);
            return Err(err);
        }
    }
    Ok(file)
}

pub fn create(dir: &Path) -> io::Result<File> {
    crate::util::create_helper(
        dir,
        OsStr::new(".tmp"),
        OsStr::new(""),
        crate::NUM_RAND_CHARS,
        |path| {
            let file = create_named(&path, &mut OpenOptions::new(), None)?;
            fs::remove_file(path)?;
            Ok(file)
        },
    )
}

pub fn reopen(file: &File, path: &Path) -> io::Result<File> {
    let reopened = OpenOptions::new().read(true).write(true).open(path)?;
    let id = |f: &File| {
        moto_rt::fs::get_file_attr(f.as_raw_fd())
            .map(|attr| attr.entry_id)
            .map_err(io_error)
    };
    let expected = id(file)?;
    if expected == 0 || expected != id(&reopened)? {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "temporary file was replaced",
        ));
    }
    Ok(reopened)
}

pub fn persist(old: &Path, new: &Path, overwrite: bool) -> io::Result<()> {
    if overwrite {
        fs::rename(old, new)
    } else {
        fn utf8(path: &Path) -> io::Result<&str> {
            path.to_str()
                .ok_or_else(|| io::ErrorKind::InvalidInput.into())
        }
        moto_rt::fs::move_noreplace(utf8(old)?, utf8(new)?).map_err(io_error)
    }
}

pub fn keep(_: &Path) -> io::Result<()> {
    Ok(())
}
