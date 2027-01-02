use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    servers,
    sys::{self, write_atomic},
};

const BUILTIN: &str = include_str!("../profiles/builtin.toml");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub processes: Vec<String>,
    /// Relative to the game's install directory.
    pub log_file: Option<String>,
    /// Text in the log directly before `ip:port`.
    pub log_marker: Option<String>,
    /// Name of a list in `profiles/servers.toml`.
    pub servers: Option<String>,
    /// Tells the player how to use the nearest server in this game.
    pub server_setting: Option<String>,
    pub net_mode: Option<NetMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetMode {
    pub documents_path: String,
    #[cfg_attr(windows, allow(dead_code))]
    pub steam_app_id: Option<u32>,
    pub key: String,
    pub values: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    #[serde(default)]
    game: Vec<Profile>,
}

impl Profile {
    pub fn ad_hoc(name: &str, processes: Vec<String>) -> Result<Self> {
        Self::simple("custom".into(), name, processes)
    }

    fn simple(id: String, name: &str, processes: Vec<String>) -> Result<Self> {
        let profile = Self {
            id,
            name: name.into(),
            processes,
            log_file: None,
            log_marker: None,
            servers: None,
            server_setting: None,
            net_mode: None,
        };
        profile.validate()?;
        Ok(profile)
    }

    fn validate(&self) -> Result<()> {
        if self.id.is_empty() {
            return Err(self.invalid("the name needs at least one letter or digit"));
        }
        if self.processes.is_empty() {
            return Err(self.invalid("processes is empty"));
        }
        if self.log_file.is_some() != self.log_marker.is_some() {
            return Err(self.invalid("log_file and log_marker must be set together"));
        }
        if self.servers.as_ref().is_some_and(|s| !servers::is_known(s)) {
            return Err(self.invalid("servers names a list that netlane does not have"));
        }
        self.processes.iter().try_for_each(|p| check_executable(p))
    }

    /// False if it only consists of programs that are no games, such as the chat of a store.
    pub fn is_game(&self) -> bool {
        !self.processes.iter().all(|exe| is_no_game(exe))
    }

    fn invalid(&self, reason: &str) -> Error {
        Error::ProfileInvalid {
            id: self.id.clone(),
            reason: reason.into(),
        }
    }
}

/// Programs that stay open beside games, and that a click can turn into a "game" by mistake. Game
/// stores even keep some of them in the folders of their games.
const NO_GAMES: [&str; 22] = [
    "Battle.net.exe",
    "Discord.exe",
    "EADesktop.exe",
    "EpicGamesLauncher.exe",
    "EpicWebHelper.exe",
    "GalaxyClient.exe",
    "Riot Client.exe",
    "RiotClientServices.exe",
    "Spotify.exe",
    "Telegram.exe",
    "UbisoftConnect.exe",
    "WhatsApp.exe",
    "XboxPcApp.exe",
    "brave.exe",
    "chrome.exe",
    "firefox.exe",
    "msedge.exe",
    "obs64.exe",
    "opera.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "upc.exe",
];

/// Whether this program is known to be something else than a game.
pub fn is_no_game(exe: &str) -> bool {
    NO_GAMES.iter().any(|name| name.eq_ignore_ascii_case(exe))
}

/// These names end up in a PowerShell command, so anything beyond a plain file name is rejected.
pub fn check_executable(name: &str) -> Result<()> {
    let plain = name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ' | '+'));
    if plain && !name.trim_matches(['.', ' ']).is_empty() && name.len() <= 128 {
        Ok(())
    } else {
        Err(Error::InvalidExecutable(name.into()))
    }
}

/// The first profile with an id wins: `user_file`, then saved games, then built-in ones.
pub fn load(user_file: Option<&Path>) -> Result<Vec<Profile>> {
    let mut profiles = match user_file {
        Some(path) => {
            let text = fs::read_to_string(path).map_err(Error::file("read", path))?;
            parse(&text, path)?
        }
        None => Vec::new(),
    };
    // Lists from before version 0.16.0 can hold the chat of a store, which always runs and so
    // would stay chosen next to the real game.
    for other in saved()?
        .into_iter()
        .filter(Profile::is_game)
        .chain(parse(BUILTIN, Path::new("builtin.toml"))?)
    {
        if !profiles.iter().any(|p| p.id == other.id) {
            profiles.push(other);
        }
    }
    Ok(profiles)
}

/// The built-in games and the reason, if a file with more games cannot be used. A damaged file
/// must not keep the window from opening.
pub fn load_what_works(user_file: Option<&Path>) -> (Vec<Profile>, Option<Error>) {
    match load(user_file) {
        Ok(profiles) => (profiles, None),
        Err(error) => {
            let builtin = parse(BUILTIN, Path::new("builtin.toml")).unwrap_or_default();
            (builtin, Some(error))
        }
    }
}

/// Known games that are running now, in list order.
pub fn running(profiles: &[Profile]) -> Result<Vec<&Profile>> {
    let names = sys::process_names()?;
    let is_running = |p: &&Profile| {
        p.processes
            .iter()
            .any(|exe| names.iter().any(|n| n.eq_ignore_ascii_case(exe)))
    };
    Ok(profiles.iter().filter(is_running).collect())
}

/// Where games added by the user are kept.
pub fn saved_path() -> Result<PathBuf> {
    sys::config_dir()
        .map(|dir| dir.join("netlane").join("games.toml"))
        .ok_or(Error::NoConfigDir)
}

/// Games added by the user.
pub fn saved() -> Result<Vec<Profile>> {
    // Without a home directory nothing can have been saved, and built-in games still work.
    saved_path().map_or_else(|_| Ok(Vec::new()), |path| parse(&read_saved(&path)?, &path))
}

/// Adds a game to the user's list and returns it.
pub fn save(name: &str, process: &str) -> Result<Profile> {
    let known = load(None)?;
    save_to(&saved_path()?, &known, name, process)
}

/// Removes a game from the user's list. Built-in games cannot be removed.
pub fn forget(id: &str) -> Result<Profile> {
    forget_in(&saved_path()?, id)
}

/// Puts a damaged list aside, so that games can be added again. Returns where it is now.
pub fn start_over() -> Result<PathBuf> {
    put_aside(&saved_path()?)
}

/// Whether the list of added games is there, but cannot be used.
pub fn is_list_damaged() -> bool {
    matches!(
        saved(),
        Err(Error::ProfileSyntax { .. } | Error::ProfileInvalid { .. })
    )
}

fn put_aside(path: &Path) -> Result<PathBuf> {
    let aside = (1..)
        .map(|number| path.with_file_name(format!("games-damaged-{number}.toml")))
        .find(|aside| !aside.exists())
        .unwrap_or_else(|| path.with_extension("damaged"));
    fs::rename(path, &aside).map_err(Error::file("rename", path))?;
    Ok(aside)
}

fn read_saved(path: &Path) -> Result<String> {
    match fs::read(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        // Broken characters become a syntax error, which tells the player what to do.
        read => read
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(Error::file("read", path)),
    }
}

fn save_to(path: &Path, known: &[Profile], name: &str, process: &str) -> Result<Profile> {
    let process = process.trim();
    let name = match name.trim() {
        "" => process,
        name => name,
    };
    if is_no_game(process) {
        return Err(Error::NotAGame(process.into()));
    }
    let profile = Profile::simple(slug(name), name, vec![process.into()])?;
    if known.iter().any(|p| p.id == profile.id) {
        return Err(Error::GameExists(name.into()));
    }
    // Appending keeps comments and formatting of a file edited by hand.
    let mut text = read_saved(path)?;
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(&to_toml(vec![profile.clone()])?);
    parse(&text, path)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(Error::file("create", dir))?;
    }
    write_atomic(path, &text)?;
    Ok(profile)
}

fn forget_in(path: &Path, id: &str) -> Result<Profile> {
    let mut games = parse(&read_saved(path)?, path)?;
    let index = games
        .iter()
        .position(|p| p.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| Error::NotSaved(id.into()))?;
    let removed = games.remove(index);
    // An empty list would be written as `game = []`, which cannot be appended to.
    let text = if games.is_empty() {
        String::new()
    } else {
        to_toml(games)?
    };
    write_atomic(path, &text)?;
    Ok(removed)
}

fn to_toml(game: Vec<Profile>) -> Result<String> {
    toml::to_string(&ProfileFile { game }).map_err(|e| Error::ProfileWrite(Box::new(e)))
}

/// "Counter-Strike 2" becomes "counter-strike-2", which needs no quotes on a command line.
fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn parse(text: &str, path: &Path) -> Result<Vec<Profile>> {
    let file: ProfileFile = toml::from_str(text).map_err(|source| Error::ProfileSyntax {
        path: path.into(),
        source: Box::new(source),
    })?;
    file.game.iter().try_for_each(Profile::validate)?;
    Ok(file.game)
}

pub fn select(profiles: Vec<Profile>, id: &str) -> Result<Profile> {
    let known = profiles
        .iter()
        .map(|p| p.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    profiles
        .into_iter()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| Error::UnknownGame {
            id: id.into(),
            known,
        })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_window_is_no_game() {
        let of = |exe: &str| Profile::ad_hoc("X", vec![exe.into()]).unwrap().is_game();
        assert!(!of("SteamWebHelper.exe") && !of("discord.exe"));
        assert!(of("reverse1999.exe"));
        assert!(load(None).unwrap().iter().all(Profile::is_game));
    }

    #[test]
    fn builtin_profiles_are_valid() {
        let profiles = load(None).unwrap();
        assert_eq!(select(profiles, "POE2").unwrap().name, "Path of Exile 2");
    }

    #[test]
    fn rejects_executables_that_could_escape_a_command() {
        for bad in ["a'; rm", "..", "", "dir/game.exe", "a\"b", "$(x)", "a`b"] {
            assert!(check_executable(bad).is_err(), "{bad}");
        }
        assert!(check_executable("Fallout76.exe").is_ok());
    }

    #[test]
    fn saved_games_can_be_added_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("netlane-games-{}", std::process::id()));
        let path = dir.join("games.toml");
        let _ = fs::remove_dir_all(&dir);
        let games = || parse(&read_saved(&path).unwrap(), &path).unwrap();

        assert!(games().is_empty());
        let first = save_to(&path, &games(), "Counter-Strike 2", " cs2.exe ").unwrap();
        assert_eq!(first.id, "counter-strike-2");
        assert!(matches!(
            save_to(&path, &games(), "counter strike 2", "cs2.exe"),
            Err(Error::GameExists(_))
        ));
        save_to(&path, &games(), "", "dota2.exe").unwrap();
        assert!(save_to(&path, &games(), "Bad", "a'; rm").is_err());
        assert!(save_to(&path, &games(), "!!!", "x.exe").is_err());
        assert!(matches!(
            save_to(&path, &games(), "A chat", "steamwebhelper.exe"),
            Err(Error::NotAGame(_))
        ));
        assert_eq!(games().len(), 2);
        assert_eq!(games()[0].processes, ["cs2.exe"]);

        forget_in(&path, "counter-strike-2").unwrap();
        forget_in(&path, "dota2-exe").unwrap();
        assert!(matches!(forget_in(&path, "x"), Err(Error::NotSaved(_))));
        // Adding must still work after the list became empty.
        save_to(&path, &games(), "Again", "again.exe").unwrap();
        assert_eq!(games().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_file_leaves_the_built_in_games() {
        let path = std::env::temp_dir().join(format!("netlane-bad-{}.toml", std::process::id()));
        for bytes in [&b"[[game]"[..], &[0xff, 0xfe, 0x00, 0x5b]] {
            fs::write(&path, bytes).unwrap();
            let (games, problem) = load_what_works(Some(&path));
            assert!(games.iter().any(|g| g.id == "cs2"));
            assert!(problem.is_some());
            assert!(parse(&read_saved(&path).unwrap(), &path).is_err());
        }
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_damaged_list_is_put_aside_and_kept() {
        let dir = std::env::temp_dir().join(format!("netlane-aside-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("games.toml");
        for (number, text) in ["[[bad", "worse"].into_iter().enumerate() {
            fs::write(&path, text).unwrap();
            let aside = put_aside(&path).unwrap();
            assert!(aside.ends_with(format!("games-damaged-{}.toml", number + 1)));
            assert_eq!(fs::read_to_string(aside).unwrap(), text);
            assert!(!path.exists());
        }
        save_to(&path, &[], "New", "new.exe").unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_half_configured_log() {
        let text = "[[game]]\nid='x'\nname='x'\nprocesses=['x.exe']\nlog_file='a.txt'";
        assert!(matches!(
            parse(text, Path::new("t")),
            Err(Error::ProfileInvalid { .. })
        ));
    }
}
