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
/// For winget, so that the files come from where Microsoft has checked them.
const PACKAGE: &str = "Genymobile.scrcpy";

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

/// Where scrcpy is, or `None` if it is not installed.
pub fn find() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "scrcpy.exe"
    } else {
        "scrcpy"
    };
    let on_path = std::env::var_os("PATH")?;
    std::env::split_paths(&on_path)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .or_else(|| find_package(&sys::packages_dir()?, name))
}

/// A program that was just installed is not on the path of one that runs already.
fn find_package(packages: &Path, name: &str) -> Option<PathBuf> {
    let children = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default()
    };
    let is_ours = |path: &PathBuf| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(PACKAGE))
    };
    children(packages)
        .into_iter()
        .filter(is_ours)
        .flat_map(|package| {
            let mut places = children(&package);
            places.push(package);
            places
        })
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// Installs scrcpy with the package manager of Windows. Takes a while.
pub fn install() -> Result<()> {
    if !cfg!(windows) {
        return Err(Error::PhoneToolMissing);
    }
    let status = sys::command("winget")
        .args(["install", "--id", PACKAGE, "--exact", "--silent"])
        .args(["--accept-source-agreements", "--accept-package-agreements"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| Error::PhoneToolMissing)?;
    // winget also reports a failure if it was there already.
    if status.success() || find().is_some() {
        Ok(())
    } else {
        Err(Error::PhoneToolMissing)
    }
}

/// The running picture of the phone. Closing netlane closes it too.
pub struct Mirror {
    child: Child,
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
        Ok(Self { child, output })
    }

    /// `None` while it runs. Afterwards the reason, if it did not end because it was closed.
    pub fn ended(&mut self) -> Option<Option<Trouble>> {
        let status = self.child.try_wait().ok().flatten()?;
        let output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        Some((!status.success()).then(|| Trouble::of(&output)))
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        // It is a program of our own, and it has nothing to save.
        let _ = self.child.kill();
        let _ = self.child.wait();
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
    }

    #[test]
    fn finds_what_winget_has_installed() {
        let packages = std::env::temp_dir().join(format!("netlane-phone-{}", std::process::id()));
        let tool = packages.join("Genymobile.scrcpy_Microsoft.Winget.Source_8w/scrcpy-win64-v3.3");
        std::fs::create_dir_all(&tool).unwrap();
        std::fs::create_dir_all(packages.join("Other.scrcpy")).unwrap();
        assert_eq!(find_package(&packages, "scrcpy.exe"), None);
        std::fs::write(tool.join("scrcpy.exe"), "").unwrap();
        assert_eq!(
            find_package(&packages, "scrcpy.exe"),
            Some(tool.join("scrcpy.exe"))
        );
        std::fs::remove_dir_all(&packages).unwrap();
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
