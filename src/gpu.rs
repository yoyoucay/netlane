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
    pub fan_rpm: Option<i32>,
    /// `None` when the driver does not allow changing it.
    pub limit: Option<PowerLimit>,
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
        if hotspot < 80.0 {
            Self::Cool
        } else if hotspot < 95.0 {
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

/// `None` without a supported card.
pub fn read() -> Result<Option<Reading>> {
    sys::Gpu::open()?.map(|gpu| gpu.read()).transpose()
}

/// A program that uses the graphics card.
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub exe: String,
    pub title: Option<String>,
    pub percent: f64,
    /// False for games, parts of Windows, and programs without a window.
    pub can_close: bool,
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
            App {
                title: window.map(|w| w.title.clone()),
                can_close: window.is_some_and(|w| !w.is_game) && !known_game,
                exe,
                percent,
            }
        })
        .collect())
}

/// Asks the program to close its windows. It can still ask to save, or refuse.
pub fn close(app: &App) -> Result<()> {
    if app.can_close {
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

    #[test]
    fn games_are_never_closed() {
        let app = App {
            exe: "game.exe".into(),
            title: Some("Game".into()),
            percent: 90.0,
            can_close: false,
        };
        assert!(matches!(close(&app), Err(Error::NothingToClose(_))));
    }
}
