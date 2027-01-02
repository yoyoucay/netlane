//! The language and the font that the player has chosen in netlane, for its other programs.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    fonts::Face,
    i18n::Language,
    sys,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// `None` follows the system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    pub face: Face,
}

fn path() -> Result<PathBuf> {
    sys::config_dir()
        .map(|dir| dir.join("netlane").join("look.toml"))
        .ok_or(Error::NoConfigDir)
}

impl Look {
    /// The usual look if there is none or it cannot be read.
    pub fn load() -> Self {
        path()
            .ok()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes only when something has changed.
    pub fn save(self) -> Result<()> {
        let path = path()?;
        if path.exists() && Self::load() == self {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(Error::file("create", dir))?;
        }
        sys::write_atomic(&path, &self.to_text())
    }

    fn to_text(self) -> String {
        toml::to_string(&self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_survives_the_file() {
        for language in [None, Some(Language::Indonesian)] {
            let look = Look {
                language,
                face: Face::Rajdhani,
            };
            assert_eq!(toml::from_str(&look.to_text()).ok(), Some(look));
        }
    }
}
