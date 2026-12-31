use std::{io, net::Ipv4Addr, path::PathBuf};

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
    #[error("no user settings folder found to keep games in")]
    NoConfigDir,
    #[error("'{0}' is already in the game list. Choose another name")]
    GameExists(String),
    #[error("'{0}' is not a game you added. `netlane games` lists them")]
    NotSaved(String),
    #[error("netlane has no server list for {0}")]
    NoServerList(String),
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
    #[error("{0}")]
    Elevated(String),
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
    #[error(
        "no public release of netlane was found. Get the newest setup from the person who gave you netlane"
    )]
    NoRelease,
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

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::ProfileSyntax { .. }
            | Self::ProfileInvalid { .. }
            | Self::UnknownGame { .. }
            | Self::GameExists(_)
            | Self::NotSaved(_)
            | Self::NoServerList(_)
            | Self::InvalidExecutable(_)
            | Self::InvalidNetMode { .. }
            | Self::GpuLimit { .. }
            | Self::NothingToTune(_) => 2,
            Self::NotElevated => 3,
            _ => 1,
        }
    }
}
