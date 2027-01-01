//! What each program takes from the game: processor, memory and graphics card.

use std::{
    collections::BTreeMap,
    thread,
    time::{Duration, Instant},
};

use crate::{
    error::{Error, Result},
    gpu,
    i18n::tr,
    profile::is_no_game,
    sys,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Game,
    /// Has a window that can be closed.
    Open,
    /// Runs without a window.
    Background,
    /// Part of Windows itself, or a service.
    Windows,
}

/// All processes of one program together.
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub exe: String,
    /// From its file, or the title of the window of a game. `None` if nothing is known.
    pub title: Option<String>,
    pub kind: Kind,
    /// Percent of the whole processor.
    pub cpu: f64,
    /// Bytes that become free when it closes.
    pub memory: u64,
    /// Percent of the graphics card. `None` if the system does not tell.
    pub gpu: Option<f64>,
}

impl App {
    pub fn name(&self) -> &str {
        self.title
            .as_deref()
            .unwrap_or_else(|| program_name(&self.exe))
    }

    pub fn is_heavy(&self) -> bool {
        self.cpu >= HEAVY_CPU
            || self.memory >= HEAVY_MEMORY
            || self.gpu.is_some_and(|gpu| gpu >= HEAVY_GPU)
    }

    /// Small enough that nobody has to know about it.
    fn is_tiny(&self) -> bool {
        self.cpu < 1.0 && self.memory < 100 << 20 && self.gpu.is_none_or(|gpu| gpu < 1.0)
    }
}

/// Programs that often run without a window. Their files are not read for that, because it would
/// mean to open processes that do not show themselves.
const COMMON: [(&str, &str); 14] = [
    ("Discord.exe", "Discord"),
    ("EpicGamesLauncher.exe", "Epic Games Launcher"),
    ("EpicWebHelper.exe", "Epic Games Web Helper"),
    ("GoogleDriveFS.exe", "Google Drive"),
    ("NVIDIA Overlay.exe", "NVIDIA App"),
    ("OneDrive.exe", "Microsoft OneDrive"),
    ("PhoneExperienceHost.exe", "Microsoft Phone Link"),
    ("RadeonSoftware.exe", "AMD Software"),
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("msedgewebview2.exe", "Microsoft Edge WebView2"),
    ("steam.exe", "Steam"),
    ("steamwebhelper.exe", "Steam Web Helper"),
    ("ms-teams.exe", "Microsoft Teams"),
];

/// The name that players know, or else the file name without its ending.
pub fn program_name(exe: &str) -> &str {
    COMMON
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(exe))
        .map_or_else(|| sys::without_ending(exe), |(_, name)| name)
}

pub const HEAVY_CPU: f64 = 5.0;
pub const HEAVY_MEMORY: u64 = 500 << 20;
pub const HEAVY_GPU: f64 = 10.0;
/// From here on, Windows moves programs to the disk and games stutter.
const MEMORY_ALMOST_FULL: f64 = 85.0;

/// What the whole PC does, and which programs do it.
#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub cpu: f64,
    pub memory: Memory,
    pub gpu: Option<f64>,
    /// Those that take the most come first.
    pub apps: Vec<App>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub used: u64,
    pub total: u64,
}

impl Memory {
    pub fn percent(self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        self.used as f64 / self.total as f64 * 100.0
    }
}

/// "1.4 GB" or "320 MB", as Task Manager counts them.
pub fn size(bytes: u64) -> String {
    let megabytes = bytes as f64 / f64::from(1 << 20);
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{megabytes:.0} MB")
    }
}

impl Usage {
    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &App> {
        self.apps.iter().filter(move |app| app.kind == kind)
    }

    /// Background programs that are worth a line, and how many others there are.
    pub fn background(&self) -> (Vec<&App>, usize) {
        let (tiny, shown): (Vec<_>, Vec<_>) =
            self.of(Kind::Background).partition(|app| app.is_tiny());
        (shown, tiny.len())
    }

    /// Says in one sentence whether closing something is worth it, and whether all is fine.
    pub fn advice(&self) -> (String, bool) {
        let open: Vec<&App> = self.of(Kind::Open).collect();
        let memory: u64 = open.iter().map(|app| app.memory).sum();
        let full = self.memory.percent() >= MEMORY_ALMOST_FULL;
        if full && memory >= HEAVY_MEMORY {
            let text = tr!(
                "Your memory is almost full, which can make games stutter. Open programs use {size} of it. Close the ones you don't need.",
                size = size(memory)
            );
            return (text, false);
        }
        if full {
            let text = tr(
                "Your memory is almost full, but open programs aren't the reason. Restarting your PC can help.",
            );
            return (text.into(), false);
        }
        let cpu: f64 = open.iter().map(|app| app.cpu).sum();
        let gpu: f64 = open.iter().filter_map(|app| app.gpu).sum();
        let mut takes = Vec::new();
        if cpu >= HEAVY_CPU {
            takes.push(tr!("{cpu}% of the processor", cpu = format!("{cpu:.0}")));
        }
        if gpu >= HEAVY_GPU {
            takes.push(tr!(
                "{gpu}% of the graphics card",
                gpu = format!("{:.0}", gpu.min(100.0))
            ));
        }
        if takes.is_empty() {
            let text =
                tr("No open program slows your game down. You don't need to close anything.");
            return (text.into(), true);
        }
        let text = tr!(
            "Open programs use {usage}. Close the ones you don't need.",
            usage = takes.join(tr(" and "))
        );
        (text, false)
    }
}

/// Programs that Windows needs, whatever they use.
const WINDOWS: [&str; 34] = [
    "System",
    "Registry",
    "Memory Compression",
    "Secure System",
    "ApplicationFrameHost.exe",
    "LockApp.exe",
    "MsMpEng.exe",
    "RuntimeBroker.exe",
    "SearchHost.exe",
    "SearchIndexer.exe",
    "SecurityHealthSystray.exe",
    "ShellExperienceHost.exe",
    "ShellHost.exe",
    "StartMenuExperienceHost.exe",
    "SystemSettings.exe",
    "Taskmgr.exe",
    "TextInputHost.exe",
    "UserOOBEBroker.exe",
    "audiodg.exe",
    "backgroundTaskHost.exe",
    "conhost.exe",
    "csrss.exe",
    "ctfmon.exe",
    "dllhost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "lsass.exe",
    "services.exe",
    "sihost.exe",
    "smartscreen.exe",
    "svchost.exe",
    "taskhostw.exe",
    "winlogon.exe",
];

enum Card {
    Untried,
    Open(sys::GpuLoad),
    /// Not tried again: it would fail every second.
    Unknown,
}

/// Compares two readings, because processor time only counts up.
pub struct Meter {
    card: Card,
    previous: Option<(Instant, Vec<sys::ProcessUse>)>,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            card: Card::Untried,
            previous: None,
        }
    }
}

impl Meter {
    /// `games` are the program names of games netlane knows. The first call gives `None`, because
    /// there is nothing to compare with.
    pub fn read(&mut self, games: &[String]) -> Result<Option<Usage>> {
        if matches!(self.card, Card::Untried) {
            self.card = sys::GpuLoad::open().map_or(Card::Unknown, Card::Open);
        }
        let now = (Instant::now(), sys::process_use()?);
        let Some(before) = self.previous.replace(now) else {
            return Ok(None);
        };
        let Some((at, processes)) = &self.previous else {
            return Ok(None);
        };
        let card = match &mut self.card {
            Card::Open(load) => load.sample().ok(),
            Card::Untried | Card::Unknown => None,
        };
        let names: Vec<(u32, String)> = processes.iter().map(|p| (p.pid, p.exe.clone())).collect();
        let card = card.map(|samples| gpu::by_program(&samples, &names));
        let cores = thread::available_parallelism().map_or(1, usize::from);
        let time = (*at - before.0) * cores as u32;
        let apps = programs(
            &before.1,
            processes,
            time,
            card.as_deref(),
            &sys::open_programs()?,
            games,
        );
        Ok(Some(Usage {
            cpu: apps.iter().map(|app| app.cpu).sum::<f64>().min(100.0),
            memory: sys::memory()?,
            // Unlike `sum`, this is not -0 when no program uses the card.
            gpu: card.map(|c| {
                c.iter()
                    .fold(0.0, |sum, (_, percent)| sum + percent)
                    .min(100.0)
            }),
            apps,
        }))
    }
}

fn programs(
    before: &[sys::ProcessUse],
    now: &[sys::ProcessUse],
    time: Duration,
    card: Option<&[(String, f64)]>,
    open: &[sys::Program],
    games: &[String],
) -> Vec<App> {
    let earlier: BTreeMap<u32, &sys::ProcessUse> = before.iter().map(|p| (p.pid, p)).collect();
    // Windows does not care about upper and lower case in file names.
    let mut found: BTreeMap<String, (App, bool)> = BTreeMap::new();
    for process in now {
        // A process id can be used again by another program.
        let busy = earlier
            .get(&process.pid)
            .filter(|p| p.exe == process.exe)
            .map_or(Duration::ZERO, |p| process.busy.saturating_sub(p.busy));
        let (app, only_services) = found.entry(process.exe.to_lowercase()).or_insert_with(|| {
            let app = App {
                exe: process.exe.clone(),
                title: None,
                kind: Kind::Background,
                cpu: 0.0,
                memory: 0,
                gpu: card.map(|_| 0.0),
            };
            (app, true)
        });
        app.cpu += busy.as_secs_f64() / time.as_secs_f64().max(0.001) * 100.0;
        app.memory += process.memory;
        *only_services &= process.service;
    }
    for (exe, percent) in card.unwrap_or_default() {
        if let Some((app, _)) = found.get_mut(&exe.to_lowercase()) {
            app.gpu = Some(*percent);
        }
    }
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let own = std::env::current_exe().ok();
    let own = own.as_deref().and_then(|p| p.file_name()?.to_str());
    let mut apps: Vec<App> = found
        .into_values()
        .map(|(mut app, only_services)| {
            let window = open.iter().find(|p| same(&p.exe, &app.exe));
            app.kind = if !is_no_game(&app.exe)
                && (games.iter().any(|g| same(g, &app.exe)) || window.is_some_and(|w| w.is_game))
            {
                Kind::Game
            } else if only_services || WINDOWS.iter().any(|w| same(w, &app.exe)) {
                Kind::Windows
            } else if window.is_some() {
                Kind::Open
            } else {
                Kind::Background
            };
            app.title = window.map(|w| w.name.clone());
            if own.is_some_and(|own| same(own, &app.exe)) {
                app.kind = Kind::Background;
                app.title = Some(tr("Netlane, this program").into());
            }
            app
        })
        .collect();
    // One gigabyte weighs as much as ten percent, so that all three count.
    let weight = |app: &App| {
        app.cpu + app.gpu.unwrap_or(0.0) + app.memory as f64 / f64::from(1 << 30) * 10.0
    };
    apps.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    apps
}

/// Usage of the last second.
pub fn read(games: &[String]) -> Result<Usage> {
    let mut meter = Meter::default();
    meter.read(games)?;
    thread::sleep(Duration::from_secs(1));
    meter.read(games)?.ok_or(Error::Cancelled)
}

/// Asks the program to close its windows. It can still ask to save, or refuse.
pub fn close(app: &App) -> Result<()> {
    if app.kind == Kind::Open {
        sys::close_program(&app.exe)
    } else {
        Err(Error::NothingToClose(app.exe.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exe: &str, kind: Kind) -> App {
        App {
            exe: exe.into(),
            title: None,
            kind,
            cpu: 0.0,
            memory: 0,
            gpu: Some(0.0),
        }
    }

    fn usage(used_percent: u64, apps: Vec<App>) -> Usage {
        Usage {
            cpu: 0.0,
            memory: Memory {
                used: used_percent << 30,
                total: 100 << 30,
            },
            gpu: Some(0.0),
            apps,
        }
    }

    #[test]
    fn advice_names_only_what_can_be_closed() {
        let mut browser = app("chrome.exe", Kind::Open);
        browser.gpu = Some(18.0);
        browser.memory = 2 << 30;
        let mut game = app("game.exe", Kind::Game);
        game.cpu = 60.0;
        game.memory = 8 << 30;

        let (text, fine) = usage(50, vec![game.clone(), browser.clone()]).advice();
        assert!(!fine && text.contains("18% of the graphics card"), "{text}");
        assert!(!text.contains("processor"), "{text}");
        let (text, fine) = usage(90, vec![game.clone(), browser]).advice();
        assert!(!fine && text.contains("2.0 GB"), "{text}");
        let (text, fine) = usage(90, vec![game.clone()]).advice();
        assert!(!fine && text.contains("Restarting"), "{text}");
        assert!(usage(50, vec![game]).advice().1);
    }

    #[test]
    fn processes_of_a_program_are_added_up() {
        let process = |pid, exe: &str, busy, memory, service| sys::ProcessUse {
            pid,
            exe: exe.into(),
            busy: Duration::from_millis(busy),
            memory,
            service,
        };
        let before = [
            process(1, "chrome.exe", 1000, 10, false),
            process(2, "Chrome.exe", 500, 10, false),
            process(3, "other.exe", 9000, 5, false),
            process(4, "updater.exe", 0, 5, true),
        ];
        let now = [
            process(1, "chrome.exe", 1100, 20, false),
            process(2, "Chrome.exe", 800, 30, false),
            // The id 3 belongs to a new program.
            process(3, "game.exe", 9500, 7, false),
            process(4, "updater.exe", 0, 5, true),
        ];
        let open = [sys::Program {
            exe: "chrome.exe".into(),
            name: "A page".into(),
            is_game: false,
        }];
        let card = [("game.exe".to_owned(), 70.0)];
        let apps = programs(
            &before,
            &now,
            Duration::from_secs(4),
            Some(&card),
            &open,
            &["GAME.exe".into()],
        );
        let of = |exe: &str| apps.iter().find(|a| a.exe == exe);
        let chrome = of("chrome.exe");
        assert_eq!(chrome.map(|a| (a.cpu, a.memory)), Some((10.0, 50)));
        assert_eq!(
            chrome.map(|a| (a.kind, a.name())),
            Some((Kind::Open, "A page"))
        );
        let game = of("game.exe");
        assert_eq!(
            game.map(|a| (a.cpu, a.gpu, a.kind)),
            Some((0.0, Some(70.0), Kind::Game))
        );
        assert_eq!(of("updater.exe").map(|a| a.kind), Some(Kind::Windows));
        assert_eq!(apps[0].exe, "game.exe", "the hungriest is first");
    }

    #[test]
    fn this_pc_can_be_read() {
        let usage = read(&[]).ok();
        assert!(usage.is_some_and(|u| {
            u.memory.total > u.memory.used
                && u.memory.used > 0
                && u.apps.iter().any(|app| app.memory > 0)
                && (0.0..=100.0).contains(&u.cpu)
        }));
    }

    #[test]
    fn names_and_sizes_are_readable() {
        let name = |exe: &str| app(exe, Kind::Open).name().to_owned();
        assert_eq!(name("Cloudflare WARP.exe"), "Cloudflare WARP");
        assert_eq!(name("System"), "System");
        assert_eq!(name("ä.x"), "ä.x");
        assert_eq!(size(320 << 20), "320 MB");
        assert_eq!(size(1500 << 20), "1.5 GB");
    }

    #[test]
    fn only_open_programs_can_be_closed() {
        for kind in [Kind::Game, Kind::Windows, Kind::Background] {
            assert!(matches!(
                close(&app("game.exe", kind)),
                Err(Error::NothingToClose(_))
            ));
        }
    }
}
