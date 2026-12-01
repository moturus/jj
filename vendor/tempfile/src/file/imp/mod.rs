#[cfg_attr(any(unix, target_os = "redox", target_os = "wasi"), path = "unix.rs")]
#[cfg_attr(target_os = "motor", path = "motor.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(
    not(any(unix, target_os = "redox", target_os = "wasi", target_os = "motor", windows)),
    path = "other.rs"
)]
mod platform;

pub use self::platform::*;
