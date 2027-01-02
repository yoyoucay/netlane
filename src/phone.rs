//! Shows an Android phone on this PC with scrcpy, a free tool by others that netlane starts.

use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use crate::{
    error::{Error, Result},
    sys,
};

pub const HOME: &str = "https://github.com/Genymobile/scrcpy";
/// Beside the program. The setup puts it there, see `tools/get-scrcpy.sh`.
const FOLDER: &str = "scrcpy";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Cable,
    /// The phone has to be on the cable once, and then in the same network.
    Wifi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    /// Longer side of the picture in pixels.
    pub size: u32,
    pub fps: u32,
    /// The phone stays dark while it is shown here.
    pub dark: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            size: 1920,
            fps: 60,
            dark: false,
        }
    }
}

impl Options {
    /// Short names, because the long ones differ between versions of scrcpy.
    fn arguments(self, way: Way) -> Vec<String> {
        let mut arguments = vec![
            "-m".into(),
            self.size.to_string(),
            "-b".into(),
            "12M".into(),
            format!("--max-fps={}", self.fps),
            "--window-title=Netlane phone".into(),
            // Otherwise the phone locks itself in the middle of a game.
            "-w".into(),
        ];
        if self.dark {
            arguments.push("-S".into());
        }
        if way == Way::Wifi {
            arguments.push("--tcpip".into());
        }
        arguments
    }
}

/// Why nothing is shown, as far as scrcpy tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    NoPhone,
    /// The phone asks whether it trusts this PC.
    NotAllowed,
    SeveralPhones,
    NoWifi,
    Other,
}

impl Trouble {
    fn of(output: &str) -> Self {
        let text = output.to_lowercase();
        let has = |part: &str| text.contains(part);
        if has("unauthorized") {
            Self::NotAllowed
        } else if has("multiple") && has("device") {
            Self::SeveralPhones
        } else if has("could not find any") || has("no adb device") || has("no devices") {
            Self::NoPhone
        } else if has("could not retrieve the device ip") || has("device ip not found") {
            Self::NoWifi
        } else {
            Self::Other
        }
    }
}

/// Why there is no picture, and what scrcpy says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub trouble: Trouble,
    /// For whoever helps the player. Empty if the reason is known.
    pub detail: String,
}

impl Problem {
    fn of(output: &str) -> Self {
        let trouble = Trouble::of(output);
        let said = output.lines().rfind(|line| line.starts_with("ERROR"));
        Self {
            trouble,
            detail: said
                .filter(|_| trouble == Trouble::Other)
                .unwrap_or_default()
                .into(),
        }
    }
}

/// Where scrcpy is: our own, or one that the player has installed, which is usual on Linux.
pub fn find() -> Option<PathBuf> {
    let here = std::env::current_exe().ok()?;
    let on_path = std::env::var_os("PATH").unwrap_or_default();
    find_in(here.parent()?, std::env::split_paths(&on_path))
}

fn find_in(here: &Path, others: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let name = format!("scrcpy{}", std::env::consts::EXE_SUFFIX);
    std::iter::once(here.join(FOLDER))
        .chain(others)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

/// The running picture of the phone. Closing netlane closes it too.
pub struct Mirror {
    child: Child,
    /// Talks to the phone in the background, and goes on after scrcpy. Only ours is stopped.
    helper: Option<PathBuf>,
    output: Arc<Mutex<String>>,
}

impl Mirror {
    pub fn start(way: Way, options: Options) -> Result<Self> {
        let tool = find().ok_or(Error::PhoneToolMissing)?;
        let mut child = sys::command(&tool.to_string_lossy())
            .args(options.arguments(way))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(Error::file("start", &tool))?;
        let output = Arc::<Mutex<String>>::default();
        let streams: [Option<Box<dyn std::io::Read + Send>>; 2] = [
            child.stdout.take().map(|s| Box::new(s) as _),
            child.stderr.take().map(|s| Box::new(s) as _),
        ];
        for stream in streams.into_iter().flatten() {
            let output = Arc::clone(&output);
            thread::spawn(move || {
                for line in BufReader::new(stream)
                    .lines()
                    .map_while(std::io::Result::ok)
                {
                    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
                    output.push_str(&line);
                    output.push('\n');
                }
            });
        }
        let helper = tool.with_file_name("adb.exe");
        let helper = (cfg!(windows) && helper.is_file()).then_some(helper);
        Ok(Self {
            child,
            helper,
            output,
        })
    }

    /// `None` while it runs. Afterwards the reason, if it did not end because it was closed.
    pub fn ended(&mut self) -> Option<Option<Problem>> {
        let status = self.child.try_wait().ok().flatten()?;
        let output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        Some((!status.success()).then(|| Problem::of(&output)))
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        // It is a program of our own, and it has nothing to save.
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(helper) = &self.helper {
            // Otherwise an update could not replace it.
            let _ = sys::command(&helper.to_string_lossy())
                .arg("kill-server")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn says_why_there_is_no_picture() {
        for (output, trouble) in [
            ("ERROR: Could not find any ADB device", Trouble::NoPhone),
            (
                "ERROR: Device is unauthorized:\nERROR: -->",
                Trouble::NotAllowed,
            ),
            ("ERROR: Multiple (2) ADB devices:", Trouble::SeveralPhones),
            (
                "ERROR: Could not retrieve the device IP address",
                Trouble::NoWifi,
            ),
            ("something new", Trouble::Other),
        ] {
            assert_eq!(Trouble::of(output), trouble, "{output}");
        }
        let problem = Problem::of("INFO: a\nERROR: Server connection failed\nb");
        assert_eq!(problem.detail, "ERROR: Server connection failed");
    }

    #[test]
    fn prefers_the_one_from_the_setup() {
        let here = std::env::temp_dir().join(format!("netlane-phone-{}", std::process::id()));
        let (own, other) = (here.join(FOLDER), here.join("other"));
        let name = format!("scrcpy{}", std::env::consts::EXE_SUFFIX);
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
    fn the_way_and_the_options_reach_the_tool() {
        let options = Options {
            dark: true,
            ..Options::default()
        };
        let arguments = options.arguments(Way::Wifi).join(" ");
        for part in ["-m 1920", "--max-fps=60", "-S", "--tcpip"] {
            assert!(arguments.contains(part), "{part}");
        }
        assert!(
            !Options::default()
                .arguments(Way::Cable)
                .contains(&"--tcpip".to_owned())
        );
    }
}
