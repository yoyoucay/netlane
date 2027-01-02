use std::{
    ffi::OsString,
    fs,
    io::Write,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::error::{Error, Result};

#[cfg(windows)]
mod adapters;
#[cfg(windows)]
mod frames;
#[cfg(windows)]
mod gpu_load;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod picture_window;
#[cfg(windows)]
mod radeon;
#[cfg(windows)]
mod recorder;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod wifi;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use adapters::graphics_adapters;
#[cfg(windows)]
pub use frames::{
    Counts, FrameWatch, is_frames_member, may_watch_frames, own_user, set_frames_member,
};
#[cfg(windows)]
pub use gpu_load::GpuLoad;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use overlay::Overlay;
#[cfg(windows)]
pub use picture_window::{CAN_SEE_WINDOWS, PictureWindow};
#[cfg(windows)]
pub use radeon::Gpu;
#[cfg(windows)]
pub use recorder::Recorder;
#[cfg(windows)]
pub use tray::{Tray, is_running, open_running_window, show_window};
#[cfg(windows)]
pub use wifi::{QuietWifi, wifi_signal};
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

/// Starts the window program without its window.
pub const BACKGROUND_ARG: &str = "--background";

/// What the player picked on the icon beside the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Open,
    /// Shows the overlay, or hides it.
    Overlay,
    Quit,
}

/// What one process has used so far.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessUse {
    pub pid: u32,
    pub exe: String,
    /// Processor time since its start, on all cores together.
    pub busy: Duration,
    /// Bytes that only this process uses.
    pub memory: u64,
    /// Runs for the system and not for the player.
    pub service: bool,
}

/// A program the user has open, for pickers.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub exe: String,
    /// What its makers call it, or the title of its window for a game. Other titles are not kept:
    /// they can hold the name of a chat partner or of a page.
    pub name: String,
    /// Installed where game stores put their games. Other games are not recognised.
    pub is_game: bool,
}

/// Picks the name from what the file of a program says about itself.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn friendly_name(exe: &str, said: &[Option<String>]) -> String {
    /// What tools write if the makers of a program have set nothing.
    const MEANINGLESS: [&str; 7] = [
        "application",
        "bootstrappackagedgame",
        "electron",
        "nw.js",
        "unity playback engine",
        "unityplayer",
        "unrealgame",
    ];
    const LONGEST: usize = 48;
    said.iter()
        .flatten()
        .map(|name| name.trim())
        .find(|name| {
            (2..=LONGEST).contains(&name.chars().count())
                && !MEANINGLESS.contains(&name.to_lowercase().as_str())
        })
        .map_or_else(|| without_ending(exe).to_owned(), str::to_owned)
}

/// The name of a program file without ".exe".
pub fn without_ending(exe: &str) -> &str {
    let end = exe.len().saturating_sub(4);
    match exe.get(end..) {
        Some(ending) if ending.eq_ignore_ascii_case(".exe") => &exe[..end],
        _ => exe,
    }
}

/// Judges by the install folder, so no list of games has to be kept up to date.
fn in_game_folder(path: &str) -> bool {
    const FOLDERS: [&str; 9] = [
        "/steamapps/common/",
        "/epic games/",
        "/riot games/",
        "/gog galaxy/games/",
        "/gog games/",
        "/xboxgames/",
        "/ea games/",
        "/origin games/",
        "/ubisoft game launcher/games/",
    ];
    /// Stores and tools that live beside the games.
    const NOT_GAMES: [&str; 6] = [
        "/epic games/launcher/",
        "/epic games/epic online services/",
        "/riot games/riot client/",
        "/steamapps/common/steamworks shared/",
        "/steamapps/common/steamlinuxruntime",
        "/steamapps/common/proton",
    ];
    let path = path.replace('\\', "/").to_lowercase();
    FOLDERS.iter().any(|f| path.contains(f)) && !NOT_GAMES.iter().any(|f| path.contains(f))
}

/// Left, top, width and height for a window that is larger than the room for it. It keeps its
/// shape, and stays where it is as far as possible. `None` if it fits. Both are left, top, right
/// and bottom.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn fit_into(window: [i32; 4], room: [i32; 4]) -> Option<[i32; 4]> {
    let size = |[left, top, right, bottom]: [i32; 4]| (right - left, bottom - top);
    let ((width, height), (wide, high)) = (size(window), size(room));
    if width <= 0 || height <= 0 || (width <= wide && height <= high) {
        return None;
    }
    let scale = (f64::from(wide) / f64::from(width)).min(f64::from(high) / f64::from(height));
    let scaled = |side: i32| (f64::from(side) * scale).floor() as i32;
    let (width, height) = (scaled(width), scaled(height));
    let left = window[0].min(room[2] - width).max(room[0]);
    let top = window[1].min(room[3] - height).max(room[1]);
    Some([left, top, width, height])
}

pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let temporary = with_suffix(path, ".netlane.tmp");
    let write = || {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        // Without this, a power cut can leave an empty file under the final name.
        file.sync_all()
    };
    write().map_err(Error::file("write", &temporary))?;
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
        let _ = fs::write(
            state_dir().join(LAST_ERROR),
            format!("{}\n{error}", error.for_player()),
        );
    }
}

/// Runs this program again with administrator/root rights and waits for it.
/// `args` must not contain quotes; callers pass validated executable names and file paths.
pub fn run_elevated(args: &[String]) -> Result<()> {
    let program = std::env::current_exe().map_err(|e| Error::Os("own path lookup", e))?;
    match spawn_elevated(&program, args)? {
        0 => Ok(()),
        code => Err(match fs::read_to_string(state_dir().join(LAST_ERROR)) {
            Ok(text) => {
                let (player, detail) = text.split_once('\n').unwrap_or(("", &text));
                Error::Elevated {
                    player: player.into(),
                    detail: detail.into(),
                }
            }
            Err(_) => Error::elevated(format!("the elevated step failed with code {code}")),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_the_name_their_makers_gave_them() {
        let name = |exe: &str, description: &str, product: &str| {
            let said = [description, product].map(|s| (!s.is_empty()).then(|| s.to_owned()));
            friendly_name(exe, &said)
        };
        assert_eq!(
            name("chrome.exe", "Google Chrome", "Chrome"),
            "Google Chrome"
        );
        assert_eq!(name("foo.exe", "UnityPlayer", "Foo Racing"), "Foo Racing");
        assert_eq!(name("Foo.EXE", " ", ""), "Foo");
        assert_eq!(name("foo.exe", &"long ".repeat(20), ""), "foo");
        assert_eq!(without_ending("a.b"), "a.b");
    }

    #[test]
    fn a_picture_that_is_too_high_is_made_smaller() {
        let screen = [0, 0, 1920, 1040];
        assert_eq!(fit_into([10, 10, 510, 900], screen), None);
        assert_eq!(fit_into([0, 0, 500, 2080], screen), Some([0, 0, 250, 1040]));
        assert_eq!(
            fit_into([2000, 0, 5840, 1000], [1920, 0, 3840, 1040]),
            Some([1920, 0, 1920, 500])
        );
        assert_eq!(fit_into([0, 0, 0, 0], screen), None);
    }

    #[test]
    fn games_are_told_apart_by_folder() {
        for game in [
            r"D:\SteamLibrary\steamapps\common\dota 2 beta\game\bin\win64\dota2.exe",
            r"C:\Riot Games\VALORANT\live\VALORANT.exe",
            r"C:\Program Files\Epic Games\Fortnite\FortniteClient-Win64-Shipping.exe",
            "/home/a/.steam/steam/steamapps/common/Factorio/bin/x64/factorio",
        ] {
            assert!(in_game_folder(game), "{game}");
        }
        for other in [
            r"C:\Program Files (x86)\Steam\steam.exe",
            r"C:\Program Files (x86)\Epic Games\Launcher\Portal\EpicGamesLauncher.exe",
            r"C:\Riot Games\Riot Client\RiotClientServices.exe",
            r"C:\Windows\System32\Taskmgr.exe",
            "/usr/bin/bash",
        ] {
            assert!(!in_game_folder(other), "{other}");
        }
    }
}
