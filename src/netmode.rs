use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    profile::{NetMode, Profile},
    sys::{self, with_suffix, write_atomic},
};

pub struct Setting {
    pub key: String,
    pub value: String,
    pub path: PathBuf,
}

pub fn read(profile: &Profile, config: Option<PathBuf>) -> Result<Setting> {
    let mode = mode_of(profile)?;
    let path = config
        .or_else(|| sys::net_mode_path(mode))
        .ok_or(Error::ConfigNotFound)?;
    let text = fs::read_to_string(&path).map_err(Error::file("read", &path))?;
    let range = locate(&text, &mode.key).ok_or_else(|| missing(mode, &path))?;
    Ok(Setting {
        key: mode.key.clone(),
        value: text[range].to_owned(),
        path,
    })
}

/// Returns the backup path, or `None` when the value was already set.
pub fn write(profile: &Profile, current: &Setting, value: &str) -> Result<Option<PathBuf>> {
    let mode = mode_of(profile)?;
    validate(mode, value)?;
    if value == current.value {
        return Ok(None);
    }
    if let Some(process) = sys::find_processes(&profile.processes)?.first() {
        return Err(Error::GameRunning(process.name.clone()));
    }
    let path = &current.path;
    let text = fs::read_to_string(path).map_err(Error::file("read", path))?;
    let updated = replace(&text, &mode.key, value).ok_or_else(|| missing(mode, path))?;
    let backup = with_suffix(path, ".netlane.bak");
    if !backup.exists() {
        fs::copy(path, &backup).map_err(Error::file("back up", path))?;
    }
    write_atomic(path, &updated)?;
    Ok(Some(backup))
}

fn mode_of(profile: &Profile) -> Result<&NetMode> {
    profile
        .net_mode
        .as_ref()
        .ok_or_else(|| Error::NoNetMode(profile.id.clone()))
}

fn missing(mode: &NetMode, path: &Path) -> Error {
    Error::ConfigKeyMissing {
        key: mode.key.clone(),
        path: path.into(),
    }
}

fn validate(mode: &NetMode, value: &str) -> Result<()> {
    if mode.values.iter().any(|v| v == value) {
        return Ok(());
    }
    Err(Error::InvalidNetMode {
        value: value.into(),
        allowed: mode.values.join(", "),
    })
}

/// Byte range of the value. Everything else in the file, including CRLF, stays untouched.
fn locate(text: &str, key: &str) -> Option<std::ops::Range<usize>> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        if let Some((name, value)) = content.split_once('=')
            && name.trim() == key
        {
            let start = offset + name.len() + 1;
            return Some(start..start + value.len());
        }
        offset += line.len();
    }
    None
}

fn replace(text: &str, key: &str, value: &str) -> Option<String> {
    let range = locate(text, key)?;
    let mut updated = text.to_owned();
    updated.replace_range(range, value);
    Some(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_the_exact_key_and_keeps_line_endings() {
        let text = "[NETWORKING]\r\nmy_networking_type=a\r\nnetworking_type=auto\r\nx=1\r\n";
        assert_eq!(
            replace(text, "networking_type", "predictive").as_deref(),
            Some("[NETWORKING]\r\nmy_networking_type=a\r\nnetworking_type=predictive\r\nx=1\r\n")
        );
        assert_eq!(replace(text, "missing", "x"), None);
    }
}
