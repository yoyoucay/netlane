use std::{
    ffi::OsString,
    fs,
    net::Ipv4Addr,
    path::{Path, PathBuf},
};

use crate::error::{Error, Result};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("netlane supports Windows and Linux only");

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reply {
    /// The destination itself answered.
    Echo { ms: f64 },
    /// A router answered because the TTL ran out there.
    Hop { from: Ipv4Addr, ms: f64 },
    /// No answer, or the network reported the destination as unreachable.
    Timeout,
}

#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    /// Directories that may contain the game install.
    pub dirs: Vec<PathBuf>,
}

/// A program the user has open, for pickers.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub exe: String,
    pub title: String,
}

pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let temporary = with_suffix(path, ".netlane.tmp");
    fs::write(&temporary, text).map_err(Error::file("write", &temporary))?;
    fs::rename(&temporary, path).map_err(Error::file("replace", path))
}

pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

const LAST_ERROR: &str = "last-error.txt";

/// Best effort: only the elevated child can write here, and only the window reads it.
pub fn save_last_error(error: &Error) {
    if is_elevated() && state_dir().is_dir() {
        let _ = fs::write(state_dir().join(LAST_ERROR), error.to_string());
    }
}

/// Runs this program again with administrator/root rights and waits for it.
/// `args` must not contain quotes; callers pass validated executable names and file paths.
pub fn run_elevated(args: &[String]) -> Result<()> {
    let program = std::env::current_exe().map_err(|e| Error::Os("own path lookup", e))?;
    match spawn_elevated(&program, args)? {
        0 => Ok(()),
        code => Err(Error::Elevated(
            fs::read_to_string(state_dir().join(LAST_ERROR))
                .unwrap_or_else(|_| format!("the elevated step failed with code {code}")),
        )),
    }
}
