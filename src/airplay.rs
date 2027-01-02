//! Shows an iPhone on this PC with UxPlay, a program by others that netlane starts.
//!
//! On Windows, the setup brings it along, see `tools/get-uxplay.sh`. It is under the GPL, so it
//! stays a program of its own and never becomes part of netlane.

use std::{
    env,
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    sys,
    tool::{End, Tool},
};

pub const HOME: &str = "https://github.com/FDH2/UxPlay";
/// The iPhone lists the PC under this name.
pub const NAME: &str = "Netlane";
/// Of the window with the picture.
pub const TITLE: &str = "Netlane iPhone";
/// Beside the program.
const FOLDER: &str = "uxplay";

/// Our own, or one that the player has installed, which is usual on Linux.
pub fn find() -> Option<PathBuf> {
    let on_path = env::var_os("PATH").unwrap_or_default();
    find_in(
        env::current_exe().ok()?.parent()?,
        env::split_paths(&on_path),
    )
}

fn find_in(here: &Path, others: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let name = format!("uxplay{}", env::consts::EXE_SUFFIX);
    std::iter::once(here.join(FOLDER))
        .chain(others)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Apple's way to find devices in the network does not run.
    NoBonjour,
    Other,
}

/// Why the iPhone is not shown, and what UxPlay says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub trouble: Trouble,
    pub detail: String,
}

impl Problem {
    fn of(end: &End) -> Option<Self> {
        let said = end.output.lines().rfind(|line| {
            let line = line.to_lowercase();
            line.contains("error") || line.contains("could not") || line.contains("dnssd")
        });
        if end.success && said.is_none() {
            return None;
        }
        let detail = said.unwrap_or_default().trim().to_owned();
        let text = detail.to_lowercase();
        let about_finding = ["dns-sd", "dnssd", "bonjour"];
        let trouble = if about_finding.iter().any(|word| text.contains(word)) {
            Trouble::NoBonjour
        } else {
            Trouble::Other
        };
        Some(Self { trouble, detail })
    }
}

/// UxPlay waits for the iPhone until this is dropped.
pub struct Receiver(Tool);

impl Receiver {
    pub fn start() -> Result<Self> {
        let path = find().ok_or(Error::PhoneToolMissing)?;
        let mut command = sys::command(&path.to_string_lossy());
        command.args(["-n", NAME, "-nh", "-fps", "60"]);
        let plugins = path.with_file_name("lib").join("gstreamer-1.0");
        if plugins.is_dir() {
            // Without it, the last picture stays after the connection is lost. Older versions, which
            // Linux still has, do not know this option.
            command.arg("-nofreeze");
            // Parts of another GStreamer on this PC do not fit to ours.
            command
                .env("GST_PLUGIN_SYSTEM_PATH_1_0", plugins)
                .env_remove("GST_PLUGIN_PATH")
                .env_remove("GST_PLUGIN_PATH_1_0");
            if let Some(dir) = sys::config_dir() {
                command.env("GST_REGISTRY_1_0", dir.join("netlane").join("uxplay.cache"));
            }
        }
        Tool::start(&mut command)
            .map(Self)
            .map_err(Error::file("start", &path))
    }

    pub fn process(&self) -> u32 {
        self.0.process()
    }

    /// `None` while it runs. Afterwards the reason, if something went wrong.
    pub fn ended(&mut self) -> Option<Option<Problem>> {
        self.0.ended().map(|end| Problem::of(&end))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_one_from_the_setup() {
        let here = env::temp_dir().join(format!("netlane-airplay-{}", std::process::id()));
        let (own, other) = (here.join(FOLDER), here.join("other"));
        let name = format!("uxplay{}", env::consts::EXE_SUFFIX);
        let find = || find_in(&here, std::iter::once(other.clone()));
        for dir in [&own, &other] {
            std::fs::create_dir_all(dir).unwrap();
        }
        assert_eq!(find(), None);
        std::fs::write(other.join(&name), "").unwrap();
        assert_eq!(find(), Some(other.join(&name)));
        std::fs::write(own.join(&name), "").unwrap();
        assert_eq!(find(), Some(own.join(&name)));
        std::fs::remove_dir_all(&here).unwrap();
    }

    #[test]
    fn says_why_the_phone_does_not_find_the_pc() {
        let end = |success, output: &str| End {
            success,
            output: output.into(),
        };
        assert_eq!(Problem::of(&end(true, "UxPlay 1.68\nbye")), None);
        for (output, trouble) in [
            ("*** ERROR: No DNS-SD Server found (x)", Trouble::NoBonjour),
            (
                "Could not initialize dnssd library!: error 1",
                Trouble::NoBonjour,
            ),
            ("Error initializing raop!", Trouble::Other),
            ("", Trouble::Other),
        ] {
            let problem = Problem::of(&end(false, output));
            assert_eq!(problem.map(|p| p.trouble), Some(trouble), "{output}");
        }
    }
}
