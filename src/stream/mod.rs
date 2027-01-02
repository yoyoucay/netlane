//! Sends the game to a streaming service.
//!
//! `sys::Recorder` takes pictures and sound from Windows and encodes them, `Publisher` sends them.

pub mod flv;
pub mod publisher;
pub mod rtmp;
pub mod trial;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    i18n::tr,
    report, sys,
};
use publisher::{Health, Packet, Publisher};
use rtmp::{Address, Description};

pub const AUDIO_RATE: u32 = 48_000;
pub const AUDIO_KBIT: u32 = 128;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    #[default]
    YouTube,
    Twitch,
    /// Any other, with an address from the player.
    Other,
}

impl Service {
    pub const ALL: [Self; 3] = [Self::YouTube, Self::Twitch, Self::Other];

    pub fn name(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube",
            Self::Twitch => "Twitch",
            Self::Other => tr("Other"),
        }
    }

    pub fn server(self) -> Option<&'static str> {
        match self {
            Self::YouTube => Some("rtmps://a.rtmps.youtube.com/live2"),
            Self::Twitch => Some("rtmps://live.twitch.tv/app"),
            Self::Other => None,
        }
    }

    /// Under this name, Windows keeps the key. `tools/installer.nsi` removes the same ones.
    fn secret(self) -> &'static str {
        match self {
            Self::YouTube => "netlane-stream-youtube",
            Self::Twitch => "netlane-stream-twitch",
            Self::Other => "netlane-stream-other",
        }
    }

    /// The key that was kept on this PC, or nothing.
    pub fn kept_key(self) -> String {
        sys::secret(self.secret()).unwrap_or_default()
    }

    /// An empty key removes the one that was kept.
    pub fn keep_key(self, key: &str) -> Result<()> {
        sys::keep_secret(self.secret(), key.trim())
    }

    /// Where the player finds the key.
    pub fn key_page(self) -> Option<&'static str> {
        match self {
            Self::YouTube => Some("https://www.youtube.com/live_dashboard"),
            Self::Twitch => Some("https://dashboard.twitch.tv/settings/stream"),
            Self::Other => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    /// 720p with 30 pictures per second.
    Light,
    /// 720p with 60.
    #[default]
    Smooth,
    /// 1080p with 60.
    Sharp,
}

impl Quality {
    pub const ALL: [Self; 3] = [Self::Light, Self::Smooth, Self::Sharp];

    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "720p, 30 FPS",
            Self::Smooth => "720p, 60 FPS",
            Self::Sharp => "1080p, 60 FPS",
        }
    }

    pub fn plan(self) -> Plan {
        let (width, height, fps, video_kbit) = match self {
            Self::Light => (1280, 720, 30, 3000),
            Self::Smooth => (1280, 720, 60, 4500),
            // Twitch takes no more than this from most people.
            Self::Sharp => (1920, 1080, 60, 6000),
        };
        Plan {
            width,
            height,
            fps,
            video_kbit,
        }
    }

    /// Upload speed in Mbit/s that leaves room for the game.
    pub fn needs_mbit(self) -> u32 {
        let plan = self.plan();
        ((plan.video_kbit + AUDIO_KBIT) * 3 / 2).div_ceil(1000)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sound {
    /// Nothing else of the PC, so that calls and messages stay private.
    #[default]
    Game,
    Everything,
    Off,
}

impl Sound {
    pub const ALL: [Self; 3] = [Self::Game, Self::Everything, Self::Off];

    pub fn name(self) -> &'static str {
        match self {
            Self::Game => tr("Game only"),
            Self::Everything => tr("Everything on this PC"),
            Self::Off => tr("No sound"),
        }
    }
}

/// What the encoder should make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_kbit: u32,
}

impl Plan {
    pub fn description(self) -> Description {
        Description {
            width: self.width,
            height: self.height,
            fps: self.fps,
            video_kbit: self.video_kbit,
            audio_kbit: AUDIO_KBIT,
            audio_rate: AUDIO_RATE,
        }
    }
}

/// What is recorded. Only the window of the game is, and never the whole screen.
#[derive(Debug, Clone)]
pub struct Job {
    /// The programs of the game.
    pub programs: Vec<String>,
    pub plan: Plan,
    pub sound: Sound,
}

/// How the recorder works on this PC, for the player and for reports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
    pub encoder: String,
    /// The processor does the work, which costs the game some FPS.
    pub on_processor: bool,
    /// The sound of the game cannot be had alone, so there is none.
    pub silent: bool,
}

/// What went wrong, and what it is called for whoever helps the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub text: String,
    pub detail: String,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        report::remember(&error);
        Self {
            text: error.for_player(),
            detail: error.to_string(),
        }
    }
}

pub type Sink = Arc<dyn Fn(Packet) + Send + Sync>;

/// A stream that is online. Dropping it ends the stream.
pub struct Broadcast {
    /// Before the publisher, so that it stops first.
    recorder: sys::Recorder,
    publisher: Arc<Publisher>,
}

impl Broadcast {
    /// Takes some seconds. The recorder comes first, so that nothing is online without a picture.
    pub fn start(job: &Job, address: Address) -> Result<Self> {
        let publisher: Arc<std::sync::OnceLock<Arc<Publisher>>> = Arc::default();
        let recorder = sys::Recorder::start(job, {
            let publisher = Arc::clone(&publisher);
            Arc::new(move |packet| {
                if let Some(publisher) = publisher.get() {
                    publisher.send(packet);
                }
            })
        })?;
        let online = Arc::new(Publisher::start(address, &job.plan.description())?);
        let _ = publisher.set(Arc::clone(&online));
        Ok(Self {
            recorder,
            publisher: online,
        })
    }

    pub fn health(&self) -> Health {
        self.publisher.health()
    }

    pub fn setup(&self) -> &Setup {
        self.recorder.setup()
    }

    /// Why it ended by itself.
    pub fn problem(&self) -> Option<Trouble> {
        self.recorder.problem().or_else(|| self.publisher.problem())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_service_has_a_secure_address() {
        for service in Service::ALL {
            if let Some(server) = service.server() {
                assert!(server.starts_with("rtmps://"));
                Address::parse(server, "key").unwrap();
                assert!(service.key_page().unwrap().starts_with("https://"));
            }
        }
    }

    #[test]
    fn the_uninstaller_knows_every_key() {
        let setup = include_str!("../../tools/installer.nsi");
        for service in Service::ALL {
            assert!(setup.contains(service.secret()), "{service:?}");
        }
    }

    #[test]
    fn better_quality_needs_a_faster_line() {
        let needs = Quality::ALL.map(Quality::needs_mbit);
        assert_eq!(needs, [5, 7, 10]);
    }
}
