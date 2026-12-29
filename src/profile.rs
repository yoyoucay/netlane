use std::{fs, path::Path};

use serde::Deserialize;

use crate::error::{Error, Result};

const BUILTIN: &str = include_str!("../profiles/builtin.toml");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub processes: Vec<String>,
    /// Relative to the game's install directory.
    pub log_file: Option<String>,
    /// Text in the log directly before `ip:port`.
    pub log_marker: Option<String>,
    pub net_mode: Option<NetMode>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetMode {
    pub documents_path: String,
    #[cfg_attr(windows, allow(dead_code))]
    pub steam_app_id: Option<u32>,
    pub key: String,
    pub values: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    game: Vec<Profile>,
}

impl Profile {
    pub fn ad_hoc(process: &str) -> Result<Self> {
        let profile = Self {
            id: "custom".into(),
            name: process.into(),
            processes: vec![process.into()],
            log_file: None,
            log_marker: None,
            net_mode: None,
        };
        profile.validate()?;
        Ok(profile)
    }

    fn validate(&self) -> Result<()> {
        if self.processes.is_empty() {
            return Err(self.invalid("processes is empty"));
        }
        if self.log_file.is_some() != self.log_marker.is_some() {
            return Err(self.invalid("log_file and log_marker must be set together"));
        }
        self.processes.iter().try_for_each(|p| check_executable(p))
    }

    fn invalid(&self, reason: &str) -> Error {
        Error::ProfileInvalid {
            id: self.id.clone(),
            reason: reason.into(),
        }
    }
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

/// User profiles come first so they can override a built-in with the same id.
pub fn load(user_file: Option<&Path>) -> Result<Vec<Profile>> {
    let mut profiles = match user_file {
        Some(path) => {
            let text = fs::read_to_string(path).map_err(Error::file("read", path))?;
            parse(&text, path)?
        }
        None => Vec::new(),
    };
    for builtin in parse(BUILTIN, Path::new("builtin.toml"))? {
        if !profiles.iter().any(|p| p.id == builtin.id) {
            profiles.push(builtin);
        }
    }
    Ok(profiles)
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
    fn rejects_half_configured_log() {
        let text = "[[game]]\nid='x'\nname='x'\nprocesses=['x.exe']\nlog_file='a.txt'";
        assert!(matches!(
            parse(text, Path::new("t")),
            Err(Error::ProfileInvalid { .. })
        ));
    }
}
