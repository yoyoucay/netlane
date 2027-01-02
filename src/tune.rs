use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    gpu::PowerLimit,
    i18n::tr,
    profile::{Profile, check_executable},
    sys::{self, write_atomic},
};

#[cfg(windows)]
use crate::gpu;

#[cfg(windows)]
const POLICY_PREFIX: &str = "netlane-";
#[cfg(windows)]
const QOS_KEY: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\QoS";
#[cfg(windows)]
const INTERFACES_KEY: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
/// DSCP EF. Windows maps it to a higher Wi-Fi (WMM) access class than ordinary traffic.
#[cfg(windows)]
const GAME_DSCP: u8 = 46;

#[derive(Debug, Clone, PartialEq)]
pub struct Cap {
    pub exe: String,
    pub mbit: f64,
}

impl std::str::FromStr for Cap {
    type Err = String;

    fn from_str(text: &str) -> std::result::Result<Self, String> {
        let (exe, mbit) = text.split_once('=').ok_or("expected APP.exe=MBIT")?;
        check_executable(exe).map_err(|e| e.to_string())?;
        let mbit: f64 = mbit.parse().map_err(|_| "limit must be a number")?;
        if !(0.1..=10_000.0).contains(&mbit) {
            return Err("limit must be between 0.1 and 10000 Mbit/s".into());
        }
        Ok(Self {
            exe: exe.into(),
            mbit,
        })
    }
}

/// Programs that upload in the background without the player noticing.
const UPLOADERS: [&str; 12] = [
    "steam.exe",
    "EpicGamesLauncher.exe",
    "EADesktop.exe",
    "Battle.net.exe",
    "OneDrive.exe",
    "Dropbox.exe",
    "GoogleDriveFS.exe",
    "MEGAsync.exe",
    "iCloudDrive.exe",
    "qbittorrent.exe",
    "uTorrent.exe",
    "Transmission-qt.exe",
];

/// Known background uploaders among the running programs.
pub fn running_uploaders(running: &[String]) -> Vec<&'static str> {
    UPLOADERS
        .into_iter()
        .filter(|known| running.iter().any(|r| r.eq_ignore_ascii_case(known)))
        .collect()
}

pub struct Options {
    pub caps: Vec<Cap>,
    pub fast_ack: bool,
    pub uplink_mbit: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    #[cfg(windows)]
    Registry {
        key: String,
        name: String,
        value: u32,
        previous: Option<u32>,
    },
    #[cfg(windows)]
    Policy {
        name: String,
        exe: String,
        action: PolicyAction,
    },
    /// Limits are in percent above or below normal.
    #[cfg(windows)]
    GpuPower {
        id: String,
        card: String,
        percent: i32,
        previous: i32,
    },
    /// Membership in the group that may see pictures of games.
    #[cfg(windows)]
    FramesMember { user: String },
    #[cfg(target_os = "linux")]
    Shaper { interface: String, mbit: f64 },
}

/// Things that are applied and undone separately, each with a journal of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Area {
    Network,
    Gpu,
    Frames,
}

impl Area {
    pub const ALL: [Self; 3] = [Self::Network, Self::Gpu, Self::Frames];

    fn journal(self) -> Journal {
        let file = match self {
            Self::Network => "applied.json",
            Self::Gpu => "gpu.json",
            Self::Frames => "frames.json",
        };
        Journal {
            path: sys::state_dir().join(file),
        }
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    Dscp(u8),
    BitsPerSecond(u64),
}

pub fn apply(area: Area, changes: &[Change]) -> Result<()> {
    if !sys::is_elevated() {
        return Err(Error::NotElevated);
    }
    let journal = area.journal();
    if journal.path.exists() {
        return Err(Error::AlreadyTuned);
    }
    apply_all(&journal, changes)
}

/// Changes currently in effect. Empty when nothing is applied.
pub fn applied(area: Area) -> Result<Vec<Change>> {
    Ok(area.journal().load()?.unwrap_or_default())
}

/// Returns what was reverted. Empty when nothing was applied.
pub fn restore(area: Area) -> Result<Vec<Change>> {
    let journal = area.journal();
    let Some(changes) = journal.load()? else {
        return Ok(Vec::new());
    };
    if !sys::is_elevated() {
        return Err(Error::NotElevated);
    }
    revert_all(&journal, &changes)?;
    Ok(changes)
}

#[cfg(windows)]
pub fn needs_restart(changes: &[Change]) -> bool {
    changes.iter().any(|c| matches!(c, Change::Registry { .. }))
}

#[cfg(target_os = "linux")]
pub fn needs_restart(_: &[Change]) -> bool {
    false
}

/// The journal is written before the first change, so an interrupted run can still be undone.
fn apply_all(journal: &Journal, changes: &[Change]) -> Result<()> {
    journal.save(changes)?;
    let Err(cause) = changes.iter().try_for_each(Change::apply) else {
        return Ok(());
    };
    match revert_all(journal, changes) {
        Ok(()) => Err(cause),
        Err(rollback) => Err(Error::RollbackFailed {
            cause: Box::new(cause),
            rollback: Box::new(rollback),
        }),
    }
}

/// Reverting a change that was never applied is a no-op, so the whole list is always safe to undo.
/// One that cannot be undone does not keep the others, and the journal stays for another try.
fn revert_all(journal: &Journal, changes: &[Change]) -> Result<()> {
    first_error(changes.iter().rev().map(Change::revert))?;
    journal.clear()
}

/// Goes through all steps, also after one has failed.
fn first_error(steps: impl Iterator<Item = Result<()>>) -> Result<()> {
    steps.fold(Ok(()), Result::and)
}

struct Journal {
    path: PathBuf,
}

impl Journal {
    fn save(&self, changes: &[Change]) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(Error::file("create", dir))?;
        }
        let text = serde_json::to_string_pretty(changes).map_err(|source| Error::CorruptState {
            path: self.path.clone(),
            source,
        })?;
        write_atomic(&self.path, &text)
    }

    fn load(&self) -> Result<Option<Vec<Change>>> {
        if !self.path.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&self.path).map_err(Error::file("read", &self.path))?;
        let changes: Vec<Change> =
            serde_json::from_str(&text).map_err(|source| Error::CorruptState {
                path: self.path.clone(),
                source,
            })?;
        if changes.iter().all(Change::is_ours) {
            Ok(Some(changes))
        } else {
            Err(Error::UntrustedState(self.path.clone()))
        }
    }

    fn clear(&self) -> Result<()> {
        fs::remove_file(&self.path).map_err(Error::file("remove", &self.path))
    }
}

fn execute(program: &str, args: &[&str]) -> Result<String> {
    let command = || format!("{program} {}", args.join(" "));
    let output = sys::command(program)
        .args(args)
        .output()
        .map_err(|e| Error::Command {
            command: command(),
            detail: e.to_string(),
        })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(Error::Command {
        command: command(),
        detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    })
}

#[cfg(windows)]
pub fn plan(profile: &Profile, options: &Options) -> Result<Vec<Change>> {
    if options.uplink_mbit.is_some() {
        return Err(Error::NothingToTune(
            "--uplink works on Linux only. On Windows use --cap APP.exe=MBIT",
        ));
    }
    let policy = |exe: &str, action| Change::Policy {
        name: format!("{POLICY_PREFIX}{}", exe.to_lowercase()),
        exe: exe.into(),
        action,
    };
    let mut changes: Vec<Change> = profile
        .processes
        .iter()
        .map(|exe| policy(exe, PolicyAction::Dscp(GAME_DSCP)))
        .collect();
    for cap in &options.caps {
        if profile
            .processes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&cap.exe))
        {
            return Err(Error::NothingToTune("--cap would throttle the game itself"));
        }
        changes.push(policy(
            &cap.exe,
            PolicyAction::BitsPerSecond((cap.mbit * 1e6) as u64),
        ));
    }
    // Without this value Windows ignores DSCP policies on networks that are not domain-joined.
    changes.extend(registry_change(QOS_KEY, "Do not use NLA", 1)?);
    if options.fast_ack {
        let key = format!(r"{INTERFACES_KEY}\{}", sys::default_interface()?);
        changes.extend(registry_change(&key, "TcpAckFrequency", 1)?);
    }
    Ok(changes)
}

/// Lowers the power limit of the graphics card. `percent` is 0 or less.
#[cfg(windows)]
pub fn plan_gpu(percent: i32) -> Result<Vec<Change>> {
    let card = gpu::read()?.ok_or(Error::NoGpu)?;
    let limit = card.limit.ok_or(Error::NothingToTune(
        "the driver does not allow changing the power limit of this card",
    ))?;
    limit.check(percent)?;
    if limit.percent == percent {
        return Err(Error::NothingToTune("the card already has this limit"));
    }
    Ok(vec![Change::GpuPower {
        id: card.id,
        card: card.name,
        percent,
        previous: limit.percent,
    }])
}

#[cfg(target_os = "linux")]
pub fn plan_gpu(_: i32) -> Result<Vec<Change>> {
    Err(Error::NoGpu)
}

/// Lets a user see pictures of games. Without a name, it is the user of this program.
#[cfg(windows)]
pub fn plan_frames(user: Option<String>) -> Result<Vec<Change>> {
    let user = user.map_or_else(sys::own_user, Ok)?;
    if !is_user_id(&user) {
        return Err(Error::NothingToTune("this is no id of a user"));
    }
    // Undoing would take away what somebody else has set.
    if sys::is_frames_member(&user)? {
        return Err(Error::NothingToTune(
            "this user may see FPS already. Sign in to Windows again",
        ));
    }
    Ok(vec![Change::FramesMember { user }])
}

#[cfg(target_os = "linux")]
pub fn plan_frames(_: Option<String>) -> Result<Vec<Change>> {
    Err(Error::NothingToTune("FPS can be read on Windows only"))
}

/// A person on this PC, in a domain or with a work account, but no group and no service.
#[cfg(windows)]
fn is_user_id(text: &str) -> bool {
    ["S-1-5-21-", "S-1-12-1-"].iter().any(|start| {
        text.strip_prefix(start).is_some_and(|rest| {
            let parts: Vec<&str> = rest.split('-').collect();
            parts.len() == 4 && parts.iter().all(|part| part.parse::<u32>().is_ok())
        })
    })
}

/// The power limit among these changes, in percent.
#[cfg(windows)]
pub fn gpu_limit(changes: &[Change]) -> Option<i32> {
    changes.iter().find_map(|change| match change {
        Change::GpuPower { percent, .. } => Some(*percent),
        _ => None,
    })
}

#[cfg(target_os = "linux")]
pub fn gpu_limit(_: &[Change]) -> Option<i32> {
    None
}

/// False when the card no longer has the limit that was applied.
#[cfg(windows)]
pub fn gpu_limit_holds(changes: &[Change], now: Option<PowerLimit>) -> bool {
    changes.iter().all(|change| match change {
        // A limit that cannot be read is no proof that it changed.
        Change::GpuPower { percent, .. } => now.is_none_or(|limit| limit.percent == *percent),
        _ => true,
    })
}

#[cfg(target_os = "linux")]
pub fn gpu_limit_holds(_: &[Change], _: Option<PowerLimit>) -> bool {
    true
}

#[cfg(windows)]
fn registry_change(key: &str, name: &str, value: u32) -> Result<Option<Change>> {
    let previous = sys::registry_read(key, name)?;
    Ok((previous != Some(value)).then(|| Change::Registry {
        key: key.into(),
        name: name.into(),
        value,
        previous,
    }))
}

#[cfg(windows)]
impl Change {
    /// ProgramData is writable without elevation, so an elevated `restore` must not let a
    /// planted journal reach arbitrary registry keys or PowerShell text.
    fn is_ours(&self) -> bool {
        match self {
            Self::Registry { key, name, .. } => match name.as_str() {
                "Do not use NLA" => key == QOS_KEY,
                "TcpAckFrequency" => key
                    .strip_prefix(INTERFACES_KEY)
                    .and_then(|rest| rest.strip_prefix(r"\{"))
                    .and_then(|rest| rest.strip_suffix('}'))
                    .is_some_and(|id| id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')),
                _ => false,
            },
            Self::Policy { name, exe, .. } => {
                name.starts_with(POLICY_PREFIX)
                    && check_executable(name).is_ok()
                    && check_executable(exe).is_ok()
            }
            // The driver's own range is checked when the value is set.
            Self::GpuPower {
                percent, previous, ..
            } => [percent, previous]
                .into_iter()
                .all(|p| (-100..=100).contains(p)),
            Self::FramesMember { user } => is_user_id(user),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Registry { name, .. } if name == "TcpAckFrequency" => {
                tr("Answer the game server without delay. Requires a Windows restart").into()
            }
            Self::Registry { .. } => {
                tr("Allow Windows to give programs priority. Requires a Windows restart").into()
            }
            Self::FramesMember { .. } => tr("Let your Windows user see the FPS of games").into(),
            Self::GpuPower { card, percent, .. } => match percent {
                0 => tr!("Use the normal power of {card}", card = card),
                _ => tr!(
                    "Limit the power of {card} to {percent}% below normal",
                    card = card,
                    percent = -percent
                ),
            },
            Self::Policy { exe, action, .. } => match action {
                PolicyAction::Dscp(_) => tr!("Give {exe} priority on the network", exe = exe),
                PolicyAction::BitsPerSecond(bits) => {
                    tr!(
                        "Limit uploads of {exe} to {mbit} Mbit/s",
                        exe = exe,
                        mbit = format!("{:.1}", *bits as f64 / 1e6)
                    )
                }
            },
        }
    }

    /// The exact change, for those who want to check it.
    pub fn technical(&self) -> String {
        match self {
            Self::Registry {
                key,
                name,
                value,
                previous,
            } => format!(
                r"Registry HKLM\{key}\{name}: {} -> {value}",
                previous.map_or_else(|| "not set".into(), |v| v.to_string())
            ),
            Self::GpuPower {
                percent, previous, ..
            } => format!("Power limit: {previous}% -> {percent}%"),
            // The id of the user stays out, because this text is part of reports.
            Self::FramesMember { .. } => "Group S-1-5-32-559: this user -> member".into(),
            Self::Policy { name, action, .. } => match action {
                PolicyAction::Dscp(dscp) => format!("QoS policy {name}: DSCP {dscp}"),
                PolicyAction::BitsPerSecond(bits) => {
                    format!("QoS policy {name}: {bits} bits per second")
                }
            },
        }
    }

    fn apply(&self) -> Result<()> {
        match self {
            Self::Registry {
                key, name, value, ..
            } => sys::registry_write(key, name, Some(*value)),
            Self::FramesMember { user } => sys::set_frames_member(user, true),
            Self::GpuPower { id, percent, .. } => {
                match sys::Gpu::open()?.map(|gpu| gpu.set_power_limit(id, *percent)) {
                    Some(Ok(true)) => Ok(()),
                    Some(Err(error)) => Err(error),
                    Some(Ok(false)) | None => Err(Error::NoGpu),
                }
            }
            Self::Policy { name, exe, action } => {
                let action = match action {
                    PolicyAction::Dscp(dscp) => format!("-DSCPAction {dscp}"),
                    PolicyAction::BitsPerSecond(bits) => {
                        format!("-ThrottleRateActionBitsPerSecond {bits}")
                    }
                };
                powershell(&format!(
                    "New-NetQosPolicy -Name '{name}' -AppPathNameMatchCondition '{exe}' -NetworkProfile All {action} | Out-Null"
                ))
            }
        }
    }

    fn revert(&self) -> Result<()> {
        match self {
            Self::Registry {
                key,
                name,
                previous,
                ..
            } => sys::registry_write(key, name, *previous),
            Self::FramesMember { user } => sys::set_frames_member(user, false),
            // Without the card or its driver the limit is gone too.
            Self::GpuPower { id, previous, .. } => sys::Gpu::open()?
                .map_or(Ok(false), |gpu| gpu.set_power_limit(id, *previous))
                .map(drop),
            Self::Policy { name, .. } => powershell(&format!(
                "if (Get-NetQosPolicy | Where-Object Name -eq '{name}') {{ Remove-NetQosPolicy -Name '{name}' -Confirm:$false }}"
            )),
        }
    }
}

#[cfg(windows)]
fn powershell(script: &str) -> Result<()> {
    let script = format!("$ErrorActionPreference = 'Stop'; {script}");
    execute(
        &sys::powershell_path(),
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
    .map(drop)
}

#[cfg(target_os = "linux")]
pub fn plan(_: &Profile, options: &Options) -> Result<Vec<Change>> {
    if !options.caps.is_empty() || options.fast_ack {
        return Err(Error::NothingToTune(
            "--cap and --fast-ack work on Windows only. On Linux use --uplink MBIT",
        ));
    }
    let mbit = options.uplink_mbit.ok_or(Error::NothingToTune(
        "pass --uplink MBIT, about 90% of the measured upload speed",
    ))?;
    let interface = sys::default_interface()?;
    let current = root_qdisc(&interface)?;
    if !current.is_empty() {
        return Err(Error::CustomQdisc {
            iface: interface,
            current,
        });
    }
    Ok(vec![Change::Shaper { interface, mbit }])
}

/// Kernel defaults have handle `0:`; anything else was configured by someone.
#[cfg(target_os = "linux")]
fn root_qdisc(interface: &str) -> Result<String> {
    let listing = execute("tc", &["qdisc", "show", "dev", interface, "root"])?;
    Ok(listing
        .lines()
        .find(|line| line.split_whitespace().nth(2).is_some_and(|h| h != "0:"))
        .unwrap_or_default()
        .trim()
        .to_owned())
}

#[cfg(target_os = "linux")]
impl Change {
    /// Only root can write the journal on Linux.
    fn is_ours(&self) -> bool {
        true
    }

    pub fn describe(&self) -> String {
        let Self::Shaper { mbit, .. } = self;
        tr!("Limit all uploads to {mbit} Mbit/s", mbit = mbit)
    }

    /// The exact change, for those who want to check it.
    pub fn technical(&self) -> String {
        let Self::Shaper { interface, .. } = self;
        format!("CAKE queue on {interface}")
    }

    fn apply(&self) -> Result<()> {
        let Self::Shaper { interface, mbit } = self;
        let rate = format!("{}kbit", (mbit * 1000.0) as u64);
        execute(
            "tc",
            &[
                "qdisc",
                "add",
                "dev",
                interface,
                "root",
                "cake",
                "bandwidth",
                &rate,
                "diffserv4",
                "nat",
            ],
        )
        .map(drop)
    }

    fn revert(&self) -> Result<()> {
        let Self::Shaper { interface, .. } = self;
        if root_qdisc(interface)?.starts_with("qdisc cake ") {
            execute("tc", &["qdisc", "del", "dev", interface, "root"])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_uploaders_by_name_only() {
        let running = ["ONEDRIVE.EXE", "cs2.exe", "steam.exe"].map(String::from);
        assert_eq!(running_uploaders(&running), ["steam.exe", "OneDrive.exe"]);
    }

    #[test]
    fn a_failed_step_does_not_stop_the_others() {
        let mut tried = 0;
        let steps = [Ok(()), Err(Error::NoGpu), Err(Error::NotElevated), Ok(())];
        let result = first_error(steps.into_iter().inspect(|_| tried += 1));
        assert!(matches!(result, Err(Error::NoGpu)));
        assert_eq!(tried, 4);
    }

    #[test]
    fn cap_parsing() {
        assert_eq!(
            "steam.exe=2.5".parse(),
            Ok(Cap {
                exe: "steam.exe".into(),
                mbit: 2.5
            })
        );
        for bad in [
            "steam.exe",
            "steam.exe=0",
            "steam.exe=nan",
            "a';x=1",
            "steam.exe=-1",
        ] {
            assert!(bad.parse::<Cap>().is_err(), "{bad}");
        }
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn planted_journal_entries_are_rejected() {
        let registry = |key: &str, name: &str| Change::Registry {
            key: key.into(),
            name: name.into(),
            value: 1,
            previous: Some(0),
        };
        let interface = format!(r"{INTERFACES_KEY}\{{0A-1B}}");
        assert!(registry(QOS_KEY, "Do not use NLA").is_ours());
        assert!(registry(&interface, "TcpAckFrequency").is_ours());
        assert!(!registry(QOS_KEY, "EnableLUA").is_ours());
        assert!(!registry(r"SOFTWARE\X", "TcpAckFrequency").is_ours());
        assert!(!registry(&format!(r"{interface}\..\x}}"), "TcpAckFrequency").is_ours());
        let policy = Change::Policy {
            name: "netlane-a'; calc #".into(),
            exe: "a.exe".into(),
            action: PolicyAction::Dscp(46),
        };
        assert!(!policy.is_ours());
        let power = |previous| Change::GpuPower {
            id: "card".into(),
            card: "Card".into(),
            percent: -6,
            previous,
        };
        let member = |user: &str| Change::FramesMember { user: user.into() };
        assert!(member("S-1-5-21-1-22-333-1001").is_ours());
        for bad in [
            "S-1-5-32-544",
            "S-1-1-0",
            "S-1-5-21-1-2-3",
            "S-1-5-21-1-2-3-x",
        ] {
            assert!(!member(bad).is_ours(), "{bad}");
        }
        assert!(power(0).is_ours());
        assert!(!power(400).is_ours());
    }
}
