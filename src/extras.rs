//! Programs beside netlane that not everybody wants. The setup installs those that were picked,
//! and netlane shows only those that are there. Each runs by itself: if one fails, netlane and
//! the game go on.

use std::{path::PathBuf, process::Command};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    /// Shows an Android phone on this PC.
    Mirror,
    /// Sends the game to YouTube or Twitch.
    Livestream,
}

impl Extra {
    pub const ALL: [Self; 2] = [Self::Mirror, Self::Livestream];

    /// The program, without ".exe". Also names the folder with its settings.
    pub fn file(self) -> &'static str {
        match self {
            Self::Mirror => "netlane-mirror",
            Self::Livestream => "netlane-livestream",
        }
    }

    /// Of its window and in the Start menu. `tools/installer.nsi` has the same names.
    pub fn title(self) -> &'static str {
        match self {
            Self::Mirror => "Netlane Screen Mirroring",
            Self::Livestream => "Netlane Livestream",
        }
    }

    fn path(self) -> Option<PathBuf> {
        let here = std::env::current_exe().ok()?;
        let name = format!("{}{}", self.file(), std::env::consts::EXE_SUFFIX);
        Some(here.with_file_name(name)).filter(|path| path.is_file())
    }

    pub fn is_installed(self) -> bool {
        self.path().is_some()
    }

    /// If it is open already, it comes to the front.
    pub fn open(self) -> Result<()> {
        let path = self.path().ok_or(Error::ExtraMissing)?;
        Command::new(&path)
            .spawn()
            .map(drop)
            .map_err(Error::file("start", &path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setup_knows_every_extra() {
        let setup = include_str!("../tools/installer.nsi");
        for extra in Extra::ALL {
            let shortcut = format!(
                "CreateShortcut \"$SMPROGRAMS\\{}.lnk\" \"$INSTDIR\\{}.exe\"",
                extra.title(),
                extra.file()
            );
            assert!(setup.contains(&shortcut), "{shortcut}");
        }
    }
}
