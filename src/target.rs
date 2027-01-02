use std::{fmt, net::Ipv4Addr};

use crate::{
    discover::{self, Session},
    error::Result,
    i18n::tr,
    profile::Profile,
};

const REFERENCE: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub address: Ipv4Addr,
    label: String,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Server,
    /// A public address, measured until the game starts.
    /// The player has not chosen a game.
    NoGame,
    GameNotRunning,
    /// A public address, because the running game shows no server.
    ServerUnknown,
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
            kind: Kind::Server,
        })
    }

    pub fn from_game(profile: &Profile) -> Result<Self> {
        let session = discover::find_session(profile)?;
        Ok(match session {
            Session::Server(server) => Self {
                address: *server.ip(),
                label: tr!(
                    "{game} server {server}",
                    game = profile.name,
                    server = server
                ),
                kind: Kind::Server,
            },
            Session::NotRunning => Self::reference(
                tr!(
                    "{game} isn't open yet. Until then, this shows your internet connection.",
                    game = profile.name
                ),
                Kind::GameNotRunning,
            ),
            Session::NoServer => Self::reference(
                tr!(
                    "{game} doesn't show its server yet. Until then, this shows your internet connection.",
                    game = profile.name
                ),
                Kind::ServerUnknown,
            ),
        })
    }

    /// The internet connection, as long as the player has not chosen a game.
    pub fn internet() -> Self {
        Self::reference(
            tr("Start your game, or choose it at the top right. Until then, this shows your internet connection.").into(),
            Kind::NoGame,
        )
    }

    /// False when no game server was found and a public address is measured instead.
    pub fn is_game_server(&self) -> bool {
        self.kind == Kind::Server
    }

    /// True while the game itself has not been started.
    pub fn waits_for_game(&self) -> bool {
        matches!(self.kind, Kind::GameNotRunning | Kind::NoGame)
    }

    pub fn has_no_game(&self) -> bool {
        self.kind == Kind::NoGame
    }

    fn reference(label: String, kind: Kind) -> Self {
        Self {
            address: REFERENCE,
            label,
            kind,
        }
    }
}
