use std::{fmt, net::Ipv4Addr};

use crate::{
    discover::{self, Session},
    error::Result,
    profile::Profile,
};

const REFERENCE: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub address: Ipv4Addr,
    label: String,
    is_reference: bool,
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

impl Target {
    pub fn manual(host: &str) -> Result<Self> {
        let address = discover::resolve(host)?;
        Ok(Self {
            address,
            label: if host == address.to_string() {
                host.into()
            } else {
                format!("{host} ({address})")
            },
            is_reference: false,
        })
    }

    pub fn from_game(profile: &Profile) -> Result<Self> {
        let session = discover::find_session(profile)?;
        Ok(match session {
            Session::Server(server) => Self {
                address: *server.ip(),
                label: format!("{} server {server}", profile.name),
                is_reference: false,
            },
            Session::NotRunning => Self::reference(profile, "is not running"),
            Session::NoServer => Self::reference(profile, "shows no server connection"),
        })
    }

    /// False when no game server was found and a public address is measured instead.
    pub fn is_game_server(&self) -> bool {
        !self.is_reference
    }

    fn reference(profile: &Profile, why: &str) -> Self {
        Self {
            address: REFERENCE,
            label: format!(
                "{} {why}. Measuring your line against {REFERENCE} until then",
                profile.name
            ),
            is_reference: true,
        }
    }
}
