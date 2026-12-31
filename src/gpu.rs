//! Temperature and power of the graphics card.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use crate::{
    error::{Error, Result},
    sys,
};

const READ_EVERY: Duration = Duration::from_secs(1);
/// An open interface does not notice when another program changes the power limit.
const READINGS_PER_OPENING: usize = 5;
/// Heat changes slowly, and reading should not cost the game anything.
const WATCH_EVERY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Stays the same after a restart, unlike the position in the list.
    pub id: String,
    pub name: String,
    pub temperature: Option<f64>,
    /// Hottest point of the chip. This one decides when the card slows down.
    pub hotspot: Option<f64>,
    pub watts: Option<f64>,
    /// Of the most the card may use. Known where watts are not.
    pub power_percent: Option<f64>,
    pub fan_rpm: Option<i32>,
    /// Temperature at which the card starts to slow itself down.
    pub slows_down_at: Option<f64>,
    /// `None` when the driver does not allow changing it.
    pub limit: Option<PowerLimit>,
}

impl Reading {
    /// The highest temperature known.
    pub fn hottest(&self) -> Option<f64> {
        self.hotspot.or(self.temperature)
    }

    pub fn heat(&self) -> Option<Heat> {
        if let Some(hotspot) = self.hotspot {
            return Some(Heat::of(hotspot));
        }
        let limit = self
            .slows_down_at
            .filter(|limit| PLAUSIBLE_LIMITS.contains(limit))
            .unwrap_or(USUAL_LIMIT);
        self.temperature
            .map(|t| Heat::below(t, limit - 20.0, limit - 5.0))
    }
}

/// Where cards slow down that only tell one temperature, if they do not say it themselves.
const USUAL_LIMIT: f64 = 90.0;
const PLAUSIBLE_LIMITS: std::ops::RangeInclusive<f64> = 70.0..=110.0;

/// A card as Windows describes it. Temperatures are in tenths of a degree and power in tenths of
/// a percent. Zero means that the driver says nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Adapter {
    pub name: String,
    pub vendor: u32,
    pub own_memory: u64,
    pub temperature: u32,
    pub slows_down_at: u32,
    pub power: u32,
    pub fan_rpm: u32,
    pub highest_fan_rpm: u32,
}

impl Adapter {
    const AMD: u32 = 0x1002;

    /// Games run on the card with the most memory of its own, also in laptops with two.
    fn strongest(adapters: Vec<Self>) -> Option<Self> {
        adapters.into_iter().max_by_key(|a| a.own_memory)
    }
}

impl From<Adapter> for Reading {
    fn from(adapter: Adapter) -> Self {
        // A few drivers send nonsense while the card sleeps.
        let degrees = |tenths: u32| {
            (1..1500)
                .contains(&tenths)
                .then(|| f64::from(tenths) / 10.0)
        };
        let has_fan = adapter.fan_rpm > 0 || adapter.highest_fan_rpm > 0;
        Self {
            // Only needed for the power limit, which these cards do not offer.
            id: String::new(),
            name: adapter.name.trim().to_owned(),
            temperature: degrees(adapter.temperature),
            hotspot: None,
            watts: None,
            power_percent: (adapter.power > 0).then(|| f64::from(adapter.power) / 10.0),
            fan_rpm: has_fan.then(|| i32::try_from(adapter.fan_rpm).unwrap_or(i32::MAX)),
            slows_down_at: degrees(adapter.slows_down_at),
            limit: None,
        }
    }
}

/// In percent above or below what the maker set, so 0 is normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerLimit {
    pub percent: i32,
    pub lowest: i32,
    pub step: i32,
}

impl PowerLimit {
    /// Only less power than normal, and only what the driver offers for this card.
    pub fn check(&self, percent: i32) -> Result<()> {
        let on_step = (percent - self.lowest) % self.step.max(1) == 0 || percent == 0;
        if (self.lowest..=0).contains(&percent) && on_step {
            Ok(())
        } else {
            Err(Error::GpuLimit {
                percent,
                lowest: self.lowest,
                step: self.step.max(1),
            })
        }
    }

    pub fn can_be_lowered(&self) -> bool {
        self.lowest < 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Cool,
    Warm,
    Hot,
}

impl Heat {
    /// Judges the hottest point. Current cards slow down somewhere around 100 to 110 degrees.
    pub fn of(hotspot: f64) -> Self {
        Self::below(hotspot, 80.0, 95.0)
    }

    fn below(degrees: f64, warm: f64, hot: f64) -> Self {
        if degrees < warm {
            Self::Cool
        } else if degrees < hot {
            Self::Warm
        } else {
            Self::Hot
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cool => "Cool",
            Self::Warm => "Warm",
            Self::Hot => "Hot",
        }
    }
}

/// `None` without a graphics card.
pub fn read() -> Result<Option<Reading>> {
    read_with(&mut None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Game,
    /// Has a window that can be closed.
    Open,
    /// Runs without a window.
    Background,
    /// Part of Windows itself.
    Windows,
}

/// A program that uses the graphics card.
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub exe: String,
    pub title: Option<String>,
    pub percent: f64,
    pub kind: Kind,
}

impl App {
    /// The title of its window, or else its file name without the ending.
    pub fn name(&self) -> &str {
        self.title.as_deref().unwrap_or_else(|| {
            let end = self.exe.len().saturating_sub(4);
            match self.exe.get(end..) {
                Some(ending) if ending.eq_ignore_ascii_case(".exe") => &self.exe[..end],
                _ => &self.exe,
            }
        })
    }
}

/// Programs that Windows needs, whatever they use.
const WINDOWS: [&str; 19] = [
    "System",
    "dwm.exe",
    "csrss.exe",
    "explorer.exe",
    "svchost.exe",
    "sihost.exe",
    "Taskmgr.exe",
    "SearchHost.exe",
    "SystemSettings.exe",
    "TextInputHost.exe",
    "ShellExperienceHost.exe",
    "StartMenuExperienceHost.exe",
    "ApplicationFrameHost.exe",
    "LockApp.exe",
    "RuntimeBroker.exe",
    "audiodg.exe",
    "conhost.exe",
    "services.exe",
    "winlogon.exe",
];

/// Says in one sentence whether closing something is worth it, and whether everything is fine.
pub fn advice(apps: &[App]) -> (String, bool) {
    const WORTH_IT: f64 = 10.0;
    let sum = |wanted: fn(Kind) -> bool| -> f64 {
        let used: f64 = apps
            .iter()
            .filter(|app| wanted(app.kind))
            .map(|app| app.percent)
            .sum();
        used.min(100.0)
    };
    let game = sum(|kind| kind == Kind::Game);
    let others = sum(|kind| matches!(kind, Kind::Open | Kind::Background));
    if others >= WORTH_IT {
        let text = format!(
            "Other programs use {others:.0}% of your graphics card. Close what you do not need."
        );
        (text, false)
    } else if game > 0.0 {
        let text = format!(
            "Your game uses {game:.0}%, other programs only {others:.0}%. There is nothing you need to close."
        );
        (text, true)
    } else {
        ("No game uses your graphics card right now.".into(), true)
    }
}

/// Programs by usage. Like Task Manager, it counts the busiest part of the card, because parts
/// such as 3D and video work side by side.
fn by_program(samples: &[(String, f64)], processes: &[(u32, String)]) -> Vec<(String, f64)> {
    const HIDDEN_BELOW: f64 = 0.5;
    let mut parts: BTreeMap<(&str, &str), f64> = BTreeMap::new();
    for (counter, percent) in samples {
        // For example pid_4312_luid_0x00000000_0x0000D3A2_phys_0_eng_3_engtype_VideoDecode
        let Some((pid, part)) = counter
            .strip_prefix("pid_")
            .and_then(|rest| rest.split_once('_'))
        else {
            continue;
        };
        let name = pid
            .parse()
            .ok()
            .and_then(|pid: u32| processes.iter().find(|(id, _)| *id == pid));
        if let Some((_, exe)) = name {
            *parts.entry((exe, part)).or_default() += percent;
        }
    }
    let mut programs: BTreeMap<&str, f64> = BTreeMap::new();
    for ((exe, _), percent) in parts {
        let busiest = programs.entry(exe).or_default();
        *busiest = busiest.max(percent.min(100.0));
    }
    let mut programs: Vec<(String, f64)> = programs
        .into_iter()
        .filter(|(_, percent)| *percent >= HIDDEN_BELOW)
        .map(|(exe, percent)| (exe.to_owned(), percent))
        .collect();
    programs.sort_by(|a, b| b.1.total_cmp(&a.1));
    programs
}

/// `games` are the program names of games netlane knows. They are never offered for closing.
fn apps(load: &mut sys::GpuLoad, games: &[String]) -> Result<Vec<App>> {
    let used = by_program(&load.sample()?, &sys::list_processes()?);
    let open = sys::open_programs()?;
    Ok(used
        .into_iter()
        .map(|(exe, percent)| {
            let window = open.iter().find(|p| p.exe.eq_ignore_ascii_case(&exe));
            let known_game = games.iter().any(|g| g.eq_ignore_ascii_case(&exe));
            let kind = if known_game || window.is_some_and(|w| w.is_game) {
                Kind::Game
            } else if WINDOWS.iter().any(|w| w.eq_ignore_ascii_case(&exe)) {
                Kind::Windows
            } else if window.is_some() {
                Kind::Open
            } else {
                Kind::Background
            };
            App {
                title: window.map(|w| w.title.clone()),
                kind,
                exe,
                percent,
            }
        })
        .collect())
}

/// Asks the program to close its windows. It can still ask to save, or refuse.
pub fn close(app: &App) -> Result<()> {
    if app.kind == Kind::Open {
        sys::close_program(&app.exe)
    } else {
        Err(Error::NothingToClose(app.exe.clone()))
    }
}

/// Usage of the last second.
pub fn read_apps(games: &[String]) -> Result<Vec<App>> {
    let mut load = sys::GpuLoad::open()?;
    thread::sleep(READ_EVERY);
    apps(&mut load, games)
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    /// `None` without a supported card.
    pub card: std::result::Result<Option<Reading>, String>,
    pub apps: std::result::Result<Vec<App>, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    /// The card and the programs, every second. Holds the program names of known games.
    Everything(Vec<String>),
    /// Only the card, now and then, for alerts.
    Card,
}

/// Reads the card in the background until dropped.
pub struct Monitor {
    pub detail: Detail,
    latest: Arc<Mutex<Option<Snapshot>>>,
    _stop: Sender<()>,
}

impl Monitor {
    pub fn start(detail: Detail) -> Self {
        let latest: Arc<Mutex<Option<Snapshot>>> = Arc::default();
        let (stop, stopped) = mpsc::channel::<()>();
        thread::spawn({
            let latest = Arc::clone(&latest);
            let detail = detail.clone();
            move || {
                // Kept open between readings. The driver interface stays on this one thread.
                let mut gpu = None;
                let mut load = None;
                for reading in 0usize.. {
                    if reading.is_multiple_of(READINGS_PER_OPENING) {
                        gpu = None;
                    }
                    let card = read_with(&mut gpu).map_err(|e| e.to_string());
                    let (apps, pause) = match &detail {
                        Detail::Everything(games) => {
                            let apps = apps_with(&mut load, games).map_err(|e| e.to_string());
                            (apps, READ_EVERY)
                        }
                        Detail::Card => {
                            // Another reader may need the driver before the next turn.
                            gpu = None;
                            (Ok(Vec::new()), WATCH_EVERY)
                        }
                    };
                    let snapshot = Snapshot { card, apps };
                    *latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(snapshot);
                    if stopped.recv_timeout(pause) != Err(RecvTimeoutError::Timeout) {
                        return;
                    }
                }
            }
        });
        Self {
            detail,
            latest,
            _stop: stop,
        }
    }

    /// `None` until the first reading.
    pub fn latest(&self) -> Option<Snapshot> {
        self.latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn read_with(gpu: &mut Option<sys::Gpu>) -> Result<Option<Reading>> {
    let strongest = sys::graphics_adapters().map(Adapter::strongest);
    if let Ok(Some(adapter)) = &strongest
        && adapter.vendor != Adapter::AMD
    {
        return Ok(Some(adapter.clone().into()));
    }
    // AMD's own interface knows more: the hottest point, watts and the power limit.
    match radeon(gpu) {
        Ok(Some(reading)) => Ok(Some(reading)),
        without => match strongest {
            Ok(Some(adapter)) => Ok(Some(adapter.into())),
            _ => without,
        },
    }
}

fn radeon(gpu: &mut Option<sys::Gpu>) -> Result<Option<Reading>> {
    if gpu.is_none() {
        *gpu = sys::Gpu::open()?;
    }
    let result = gpu.as_ref().map(sys::Gpu::read).transpose();
    if result.is_err() {
        // Opened again next time, in case the driver was restarted.
        *gpu = None;
    }
    result
}

/// The first call has nothing to compare with and gives an empty list.
fn apps_with(load: &mut Option<sys::GpuLoad>, games: &[String]) -> Result<Vec<App>> {
    let Some(open) = load else {
        *load = Some(sys::GpuLoad::open()?);
        return Ok(Vec::new());
    };
    let result = apps(open, games);
    if result.is_err() {
        *load = None;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_can_only_go_down_and_within_the_range() {
        let limit = PowerLimit {
            percent: 0,
            lowest: -10,
            step: 2,
        };
        for good in [-10, -4, 0] {
            assert!(limit.check(good).is_ok(), "{good}");
        }
        for bad in [-11, -5, 1, 20] {
            assert!(limit.check(bad).is_err(), "{bad}");
        }
        let odd = PowerLimit { step: 4, ..limit };
        assert!(odd.check(0).is_ok(), "normal must always be possible");
    }

    #[test]
    fn heat_changes_at_its_limits() {
        assert_eq!(Heat::of(79.9), Heat::Cool);
        assert_eq!(Heat::of(80.0), Heat::Warm);
        assert_eq!(Heat::of(95.0), Heat::Hot);
    }

    #[test]
    fn a_card_of_any_brand_is_read() {
        let nvidia = Adapter {
            name: "NVIDIA GeForce RTX 4060 ".into(),
            vendor: 0x10de,
            own_memory: 8 << 30,
            temperature: 712,
            slows_down_at: 900,
            power: 854,
            fan_rpm: 0,
            highest_fan_rpm: 3000,
        };
        let intel = Adapter {
            name: "Intel(R) UHD Graphics 770".into(),
            vendor: 0x8086,
            own_memory: 128 << 20,
            ..Adapter::default()
        };
        let strongest = Adapter::strongest(vec![intel.clone(), nvidia]);
        let reading = strongest.map(Reading::from);
        let reading = reading.as_ref();
        assert_eq!(
            reading.map(|r| r.name.as_str()),
            Some("NVIDIA GeForce RTX 4060")
        );
        assert_eq!(reading.and_then(Reading::hottest), Some(71.2));
        assert_eq!(reading.and_then(Reading::heat), Some(Heat::Warm));
        assert_eq!(reading.and_then(|r| r.power_percent), Some(85.4));
        assert_eq!(
            reading.and_then(|r| r.fan_rpm),
            Some(0),
            "a fan that stands still"
        );

        let alone = Reading::from(intel);
        assert_eq!((alone.temperature, alone.heat()), (None, None));
        assert_eq!((alone.power_percent, alone.fan_rpm), (None, None));
    }

    #[test]
    fn heat_depends_on_where_the_card_slows_down() {
        let heat = |temperature, slows_down_at| {
            Reading::from(Adapter {
                temperature,
                slows_down_at,
                ..Adapter::default()
            })
            .heat()
        };
        assert_eq!(heat(840, 0), Some(Heat::Warm));
        assert_eq!(heat(850, 0), Some(Heat::Hot));
        assert_eq!(heat(850, 1000), Some(Heat::Warm));
        assert_eq!(heat(850, 20), Some(Heat::Hot), "a useless limit is ignored");
    }

    #[test]
    fn usage_is_the_busiest_part_summed_over_processes() {
        let counter = |pid: u32, part: &str| format!("pid_{pid}_luid_0x0_0x1_phys_0_{part}");
        let samples = [
            (counter(1, "eng_0_engtype_3D"), 70.0),
            (counter(2, "eng_0_engtype_3D"), 9.0),
            (counter(3, "eng_0_engtype_3D"), 4.0),
            (counter(3, "eng_1_engtype_VideoDecode"), 12.0),
            (counter(4, "eng_0_engtype_3D"), 0.1),
            (counter(99, "eng_0_engtype_3D"), 50.0),
            ("something else".into(), 50.0),
        ];
        let processes = [
            (1, "game.exe"),
            (2, "chrome.exe"),
            (3, "chrome.exe"),
            (4, "idle.exe"),
        ]
        .map(|(pid, exe)| (pid, exe.to_owned()));
        assert_eq!(
            by_program(&samples, &processes),
            [("game.exe".into(), 70.0), ("chrome.exe".into(), 13.0)]
        );
    }

    fn app(exe: &str, percent: f64, kind: Kind) -> App {
        App {
            exe: exe.into(),
            title: None,
            percent,
            kind,
        }
    }

    #[test]
    fn advice_depends_on_what_can_be_closed() {
        let game = app("game.exe", 54.0, Kind::Game);
        let windows = app("dwm.exe", 30.0, Kind::Windows);
        let browser = app("chrome.exe", 18.0, Kind::Open);
        let (text, fine) = advice(&[game.clone(), windows.clone()]);
        assert!(fine && text.contains("54%"), "{text}");
        let (text, fine) = advice(&[game, windows.clone(), browser]);
        assert!(!fine && text.contains("18%"), "{text}");
        assert!(advice(&[windows]).0.starts_with("No game"));
    }

    #[test]
    fn names_are_readable() {
        assert_eq!(
            app("Cloudflare WARP.exe", 1.0, Kind::Open).name(),
            "Cloudflare WARP"
        );
        assert_eq!(app("System", 1.0, Kind::Windows).name(), "System");
        assert_eq!(app("ä.x", 1.0, Kind::Open).name(), "ä.x");
    }

    #[test]
    fn only_open_programs_can_be_closed() {
        for kind in [Kind::Game, Kind::Windows, Kind::Background] {
            assert!(matches!(
                close(&app("game.exe", 90.0, kind)),
                Err(Error::NothingToClose(_))
            ));
        }
    }
}
