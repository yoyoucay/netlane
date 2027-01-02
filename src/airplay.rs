//! Shows an iPhone on this PC with UxPlay, which the player has installed.
//!
//! UxPlay is not part of netlane: it has another licence, and its makers write that the legal
//! status of the part that decodes the stream is unclear. See `docs/decisions.md`.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    sys,
    tool::{End, Tool},
};

pub const HOME: &str = if cfg!(windows) {
    "https://github.com/leapbtw/uxplay-windows"
} else {
    "https://github.com/FDH2/UxPlay"
};
/// The iPhone lists the PC under this name.
pub const NAME: &str = "Netlane";

/// The server itself. netlane starts and stops it.
const SERVER: &str = "uxplay";
/// A program with a window and an icon of its own around the server. It takes no arguments.
const WITH_WINDOW: &str = "uxplay-windows";

/// Goes by the name of the file, so that the player does not start something else by mistake.
pub fn is_uxplay(path: &Path) -> bool {
    is_named(path, SERVER) || is_named(path, WITH_WINDOW)
}

fn is_named(path: &Path, name: &str) -> bool {
    let wanted = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|file| file.eq_ignore_ascii_case(&wanted))
}

/// `chosen` is the file that the player has picked, if it is still there.
pub fn find(chosen: Option<&Path>) -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").unwrap_or_default();
    let file =
        |dir: PathBuf, name: &str| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let mut places: Vec<PathBuf> = chosen.map(Path::to_owned).into_iter().collect();
    places.extend(std::env::split_paths(&on_path).map(|dir| file(dir, SERVER)));
    if cfg!(windows) {
        // Where its own instructions put it.
        places.push(file(r"C:\msys64\ucrt64\bin".into(), SERVER));
        places.push(file(r"C:\msys64\mingw64\bin".into(), SERVER));
        let programs = std::env::var_os("ProgramFiles").map(PathBuf::from);
        places.extend(programs.map(|dir| file(dir.join(WITH_WINDOW), WITH_WINDOW)));
    }
    places
        .into_iter()
        .find(|path| is_uxplay(path) && path.is_file())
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

pub enum Opened {
    Receiver(Receiver),
    /// It has a window of its own, where the player also closes it.
    WithWindow,
}

pub fn open(path: &Path) -> Result<Opened> {
    let mut command = sys::command(&path.to_string_lossy());
    // It looks for its parts from there.
    if let Some(dir) = path.parent().filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    if is_named(path, WITH_WINDOW) {
        return command
            .spawn()
            .map(|_| Opened::WithWindow)
            .map_err(Error::file("start", path));
    }
    Tool::start(command.args(["-n", NAME, "-nh", "-fps", "60"]))
        .map(|tool| Opened::Receiver(Receiver(tool)))
        .map_err(Error::file("start", path))
}

impl Receiver {
    /// `None` while it runs. Afterwards the reason, if something went wrong.
    pub fn ended(&mut self) -> Option<Option<Problem>> {
        self.0.ended().map(|end| Problem::of(&end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_uxplay_is_started() {
        let end = std::env::consts::EXE_SUFFIX;
        for name in ["uxplay", "UxPlay", "uxplay-windows"] {
            assert!(
                is_uxplay(Path::new(&format!("folder/{name}{end}"))),
                "{name}"
            );
        }
        for name in ["uxplay.txt", "bonjoursdksetup.exe", "uxplay2", ""] {
            assert!(!is_uxplay(&Path::new("folder").join(name)), "{name}");
        }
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
