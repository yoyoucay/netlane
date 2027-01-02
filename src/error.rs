use crate::{about::SUPPORT, i18n::tr};
use std::{io, net::Ipv4Addr, path::PathBuf};

#[cfg(target_os = "linux")]
const ICMP_COMMAND: &str = "sudo sysctl -w net.ipv4.ping_group_range=\"0 2147483647\"";
#[cfg(target_os = "linux")]
const ICMP_HINT: &str =
    ". Run with sudo, or once: sudo sysctl -w net.ipv4.ping_group_range=\"0 2147483647\"";
#[cfg(windows)]
const ICMP_HINT: &str = "";

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{action} {path}: {source}")]
    File {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    #[error("profile file {path}: {source}")]
    ProfileSyntax {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("invalid profile '{id}': {reason}")]
    ProfileInvalid { id: String, reason: String },
    #[error("cannot write the game list: {0}")]
    ProfileWrite(Box<toml::ser::Error>),
    #[error("no games in the last 30 days, so there is nothing to report")]
    NothingToReport,
    #[error("no user settings folder found to keep games in")]
    NoConfigDir,
    #[error("'{0}' is already in the game list. Choose another name")]
    GameExists(String),
    #[error("{0} is known to be no game, so it is not added")]
    NotAGame(String),
    #[error("'{0}' is not a game you added. `netlane games` lists them")]
    NotSaved(String),
    #[error("netlane has no server list for {0}")]
    NoServerList(String),
    #[error("no game chosen")]
    NoGameChosen,
    #[error("unknown game '{id}'. Known: {known}")]
    UnknownGame { id: String, known: String },
    #[error("cannot resolve '{host}' to an IPv4 address: {reason}")]
    Resolve { host: String, reason: String },
    #[error("invalid executable name '{0}': use a bare file name such as steam.exe")]
    InvalidExecutable(String),
    #[error("the connection cannot be tested: {0}{ICMP_HINT}")]
    IcmpUnavailable(io::Error),
    #[error(
        "nothing on the way to {0} answers. Check your internet connection. A firewall can also block the test"
    )]
    NoRoute(Ipv4Addr),
    #[error("{0} failed: {1}")]
    Os(&'static str, io::Error),
    #[error("`{command}` failed: {detail}")]
    Command { command: String, detail: String },
    #[error("administrator/root rights are required for this command")]
    NotElevated,
    #[error("something is changed already. Undo it first, or run `netlane restore`")]
    AlreadyTuned,
    #[error("the list of changes in {path} cannot be read: {source}")]
    CorruptState {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("the list of changes in {0} was not written by netlane, so it is not used")]
    UntrustedState(PathBuf),
    #[error("nothing to tune: {0}")]
    NothingToTune(&'static str),
    #[error("{cause}. Rollback also failed: {rollback}. Run `netlane restore` to retry")]
    RollbackFailed {
        cause: Box<Error>,
        rollback: Box<Error>,
    },
    #[cfg(target_os = "linux")]
    #[error("{iface} already has a custom qdisc ({current}); not overwriting it")]
    CustomQdisc { iface: String, current: String },
    #[error("{0} is running. Close it first: the game rewrites its config on exit")]
    GameRunning(String),
    #[error("profile '{0}' has no network mode setting")]
    NoNetMode(String),
    #[error("'{value}' is not valid here. Allowed: {allowed}")]
    InvalidNetMode { value: String, allowed: String },
    #[error("key '{key}' not found in {path}")]
    ConfigKeyMissing { key: String, path: PathBuf },
    #[error("cannot locate the game config. Pass it with --config")]
    ConfigNotFound,
    #[error("cancelled")]
    Cancelled,
    #[error("permission request was declined. Nothing changed")]
    ElevationDeclined,
    #[error("{detail}")]
    Elevated {
        /// As from `for_player`, in English. Empty if it is not known.
        player: String,
        detail: String,
    },
    #[error(
        "Windows does not let this user see pictures of games. Run `netlane fps --allow --apply` as administrator, then sign in again"
    )]
    FramesDenied,
    #[error("this program is not installed. Run the setup of netlane again and select it")]
    ExtraMissing,
    #[error("scrcpy is not installed. Get it from github.com/Genymobile/scrcpy")]
    PhoneToolMissing,
    #[error("the game cannot be recorded: {0}")]
    Recording(String),
    #[error("this only works on Windows: {0}")]
    WindowsOnly(&'static str),
    #[error("no window of the game is open")]
    NoGameWindow,
    #[error("this Windows has no media features. Install the Media Feature Pack from Microsoft")]
    NoMediaFeatures,
    #[error("the address or the key of the stream is not complete")]
    StreamAddress,
    #[error("the connection to the streaming service failed: {0}")]
    StreamConnection(String),
    #[error("the streaming service did not accept the stream: {0}")]
    StreamRefused(String),
    #[error("no graphics card found. Install the newest driver from its maker")]
    NoGpu,
    #[error("the graphics driver failed at {action} (code {code})")]
    Gpu { action: &'static str, code: i32 },
    #[error(
        "Windows did not tell how much the graphics card is used: {action} failed (code {code:#x})"
    )]
    GpuLoad { action: &'static str, code: u32 },
    #[error("{0} has no window that can be closed")]
    NothingToClose(String),
    #[error("automatic tuning is on in AMD Software. Set tuning to default or custom there first")]
    GpuAutoTuning,
    #[error("the driver accepted the power limit but did not use it. Nothing changed")]
    GpuLimitIgnored,
    #[error("{percent}% is not possible. Allowed is {lowest}% to 0% in steps of {step}")]
    GpuLimit {
        percent: i32,
        lowest: i32,
        step: i32,
    },
    #[error("netlane cannot update itself: {0}")]
    Update(String),
    #[error("the download was damaged, so it was not used. Please try again")]
    UpdateDamaged,
    #[error("no release of netlane was found. Look at github.com/yoyoucay/netlane/releases")]
    NoRelease,
    #[error("version {0} has no setup file")]
    NoSetup(String),
    #[error(
        "the part with downloads and uploads was left out, because {url} could not be reached: {reason}"
    )]
    LoadUnavailable { url: String, reason: String },
}

impl Error {
    pub fn file(action: &'static str, path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::File {
            action,
            path,
            source,
        }
    }

    /// For a failed step that left no message of its own.
    pub fn elevated(detail: impl Into<String>) -> Self {
        Self::Elevated {
            player: String::new(),
            detail: detail.into(),
        }
    }

    /// What went wrong and what to do next, without technical details. Those belong in the
    /// report, see `report::remember`.
    pub fn for_player(&self) -> String {
        match self {
            Self::File { .. } | Self::ProfileWrite(_) | Self::NoConfigDir => {
                tr("We couldn't read or save a file. Check that your disk isn't full, restart Netlane and try again.").into()
            }
            Self::NothingToReport => {
                tr("No games in the last 30 days. Play with Netlane running, then try again.").into()
            }
            Self::ProfileSyntax { path, .. } => tr!(
                "We couldn't read the list of games. Correct the file {path}, then restart Netlane.",
                path = path.display()
            ),
            Self::ProfileInvalid { .. } => {
                tr("This game can't be used as it is. Check its name and program, then try again.").into()
            }
            Self::GameExists(name) => tr!(
                "{name} is already in your list. Enter another name.",
                name = name
            ),
            Self::NotAGame(program) => tr!(
                "{program} isn't a game, so it can't be added. Choose your game instead.",
                program = program
            ),
            Self::NotSaved(name) => tr!("{name} isn't a game you added.", name = name),
            Self::NoServerList(name) => {
                tr!("We don't have a server list for {name} yet.", name = name)
            }
            Self::NoGameChosen => tr("Choose your game at the top right.").into(),
            Self::UnknownGame { .. } => {
                tr("This game isn't in your list. Choose a game at the top right.").into()
            }
            Self::Resolve { host, .. } => tr!(
                "We couldn't find the server {host}. Check the address and your internet connection, then try again.",
                host = host
            ),
            Self::InvalidExecutable(_) => {
                tr("Enter only the file name of the program, for example game.exe.").into()
            }
            #[cfg(target_os = "linux")]
            Self::IcmpUnavailable(_) => tr!(
                "Your system doesn't allow connection tests yet. Run this command once, then restart Netlane: {command}",
                command = ICMP_COMMAND
            ),
            #[cfg(windows)]
            Self::IcmpUnavailable(_) => {
                tr("We couldn't test your connection. Restart Netlane and try again.").into()
            }
            Self::NoRoute(_) => {
                tr("We couldn't reach the server. Check your internet connection and your firewall, then try again.").into()
            }
            Self::NotElevated | Self::ElevationDeclined => {
                tr("Nothing was changed, because permission wasn't given. Try again and allow the change when you're asked.").into()
            }
            Self::AlreadyTuned => tr("Changes are already active. Undo them first.").into(),
            Self::CorruptState { .. } | Self::UntrustedState(_) => tr!(
                "We couldn't read the list of changes, so nothing was changed. Contact support: {email}",
                email = SUPPORT
            ),
            Self::NothingToTune(_) => {
                tr("There is nothing to change yet. Choose a game or a program first.").into()
            }
            Self::RollbackFailed { .. } => {
                tr("Some changes may still be active. Undo the changes to try again.").into()
            }
            Self::GameRunning(name) => {
                tr!("{name} is open. Close it, then try again.", name = name)
            }
            Self::NoNetMode(_) | Self::InvalidNetMode { .. } => {
                tr("This setting isn't available for this game.").into()
            }
            Self::ConfigKeyMissing { .. } | Self::ConfigNotFound => {
                tr("We couldn't find the settings of this game. Start the game once, then check again.").into()
            }
            Self::Cancelled => tr("The test was cancelled.").into(),
            Self::Elevated { player, .. } if player.is_empty() => {
                tr("We couldn't finish this change. Try again.").into()
            }
            Self::Elevated { player, .. } => tr(player).into(),
            Self::Recording(_) => {
                tr("We couldn't record your game. Update your graphics driver, then try again.").into()
            }
            Self::WindowsOnly(_) => tr("This only works on Windows.").into(),
            Self::NoGameWindow => {
                tr("We can't find the window of your game. Start the game first, then try again.").into()
            }
            Self::NoMediaFeatures => {
                tr("Your Windows has no media features. Install the Media Feature Pack under Optional features in the Windows settings, then try again.").into()
            }
            Self::StreamAddress => {
                tr("The address or the stream key isn't complete. Copy both again from your streaming service.").into()
            }
            Self::StreamConnection(_) => {
                tr("We can't reach your streaming service. Check your internet connection, then start the stream again.").into()
            }
            Self::StreamRefused(_) => {
                tr("Your streaming service didn't accept the stream. Copy the stream key again, and check that no other stream is running.").into()
            }
            Self::ExtraMissing => {
                tr("This program isn't installed. Run the Netlane setup again and select it.").into()
            }
            Self::PhoneToolMissing => {
                tr("We couldn't install scrcpy, the tool that shows your phone. Open its page, install it yourself, then try again.").into()
            }
            Self::FramesDenied => {
                tr("Windows doesn't let Netlane see the FPS yet. Allow it under Settings, Overlay, then sign in to Windows again.").into()
            }
            Self::NoGpu => {
                tr("No graphics card found. Install the newest driver from its maker, then restart Netlane.").into()
            }
            Self::NothingToClose(name) => tr!("{name} has no window to close.", name = name),
            Self::GpuAutoTuning => {
                tr("Automatic tuning is on in AMD Software. Set tuning to Default or Custom there, then try again.").into()
            }
            Self::GpuLimitIgnored => {
                tr("Your graphics card didn't use the new limit. Nothing was changed.").into()
            }
            Self::GpuLimit { lowest, .. } => {
                tr!("Choose a value from {lowest}% to 0%.", lowest = lowest)
            }
            Self::Update(_) => {
                tr("We couldn't check for updates or install one. Your version still works. Check your internet connection and try again later.").into()
            }
            Self::UpdateDamaged => {
                tr("The download was damaged, so it wasn't installed. Try again.").into()
            }
            Self::NoRelease => {
                tr("We couldn't find a newer version. To check yourself, open the GitHub page under About.").into()
            }
            Self::NoSetup(version) => tr!(
                "Version {version} is available, but its setup isn't ready yet. Try again later, or open the GitHub page under About.",
                version = version
            ),
            Self::LoadUnavailable { .. } => {
                tr("The test ran without downloads and uploads, because the test server didn't answer. Check your internet connection and try again.").into()
            }
            Self::Os(..) | Self::Command { .. } | Self::Gpu { .. } | Self::GpuLoad { .. } => {
                tr!(
                    "We couldn't finish this. Restart Netlane and try again. If it happens again, contact support: {email}",
                    email = SUPPORT
                )
            }
            #[cfg(target_os = "linux")]
            Self::CustomQdisc { .. } => {
                tr("Your system already has its own network rules, so nothing was changed.").into()
            }
        }
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::ProfileSyntax { .. }
            | Self::ProfileInvalid { .. }
            | Self::UnknownGame { .. }
            | Self::GameExists(_)
            | Self::NotAGame(_)
            | Self::NotSaved(_)
            | Self::NoServerList(_)
            | Self::InvalidExecutable(_)
            | Self::InvalidNetMode { .. }
            | Self::GpuLimit { .. }
            | Self::NothingToTune(_) => 2,
            Self::NotElevated | Self::FramesDenied => 3,
            _ => 1,
        }
    }
}
