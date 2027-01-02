//! What a stretch of play was like, kept so that good and bad evenings can be compared.

use std::{collections::BTreeMap, fs, path::PathBuf};

use chrono::{DateTime, Local, TimeDelta, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

use crate::{
    analysis::{Probe, Segment, Tick, ms, times},
    daytime::Played,
    error::{Error, Result},
    frames::Smoothness,
    i18n::tr,
    sys,
};

/// Shorter ones are a wrong click or a game that did not start.
const SHORTEST: TimeDelta = TimeDelta::minutes(2);
/// Lag that returns within this time is felt as one.
const ONE_LAG: TimeDelta = TimeDelta::seconds(10);
const KEEP: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blame {
    Pc,
    Connection,
    Both,
}

/// Holds no addresses, only what the player sees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub game: String,
    /// Seconds since 1970.
    start: i64,
    seconds: i64,
    /// Typical ping in milliseconds. `None` if nothing answered.
    pub ping: Option<f64>,
    /// False if the game never showed its server, so that `ping` is that of the internet.
    pub to_server: bool,
    pub lost_percent: f64,
    /// How often it lagged, by the place that caused it.
    pub lags: [usize; 3],
    pub hottest: Option<f64>,
    /// `None` where the FPS was not read, as before version 0.21.0.
    #[serde(default)]
    pub pictures: Option<Smoothness>,
    /// Play and lag by hour of the day. Empty in games from before version 0.16.0.
    #[serde(default)]
    pub hours: BTreeMap<u8, Played>,
}

/// For example "1 h 12 min".
pub fn length(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => tr!("{minutes} min", minutes = minutes),
        (hours, 0) => tr!("{hours} h", hours = hours),
        (hours, minutes) => tr!("{hours} h {minutes} min", hours = hours, minutes = minutes),
    }
}

impl Session {
    pub fn start(&self) -> Option<DateTime<Local>> {
        Local.timestamp_opt(self.start, 0).earliest()
    }

    pub fn length(&self) -> String {
        length(self.seconds)
    }

    pub fn played(&self) -> Played {
        Played {
            seconds: u32::try_from(self.seconds).unwrap_or(0),
            lags: self.lags,
        }
    }

    pub fn lagged(&self) -> usize {
        self.lags.iter().sum()
    }

    /// The place that caused most of the lag. The nearest one wins a tie.
    pub fn main_cause(&self) -> Option<Segment> {
        Segment::ALL
            .into_iter()
            .rev()
            .max_by_key(|&s| self.lags[s as usize])
            .filter(|&s| self.lags[s as usize] > 0)
    }

    /// The lag in words, for example "Your game lagged 3 times, mostly because of your internet."
    pub fn lag_in_words(&self) -> String {
        let Some(cause) = self.main_cause() else {
            return tr("Your game didn't lag.").into();
        };
        let place = match cause {
            Segment::Lan => tr("your home network"),
            Segment::Isp => tr("your internet"),
            Segment::Remote => tr("the game server or the route to it"),
        };
        let mostly = if self.lags[cause as usize] < self.lagged() {
            tr("mostly ")
        } else {
            ""
        };
        tr!(
            "Your game lagged {times}, {mostly}because of {place}.",
            times = times(self.lagged()),
            mostly = mostly,
            place = place
        )
    }

    /// For example "92 FPS on average, 61 in the slowest moments, 3 stutters."
    pub fn fps_in_words(&self) -> Option<String> {
        let pictures = self.pictures?;
        Some(tr!(
            "{average} FPS on average, {low} in the slowest moments, {count} stutters.",
            average = format!("{:.0}", pictures.average),
            low = format!("{:.0}", pictures.low),
            count = pictures.stutters
        ))
    }

    /// Whether the internet or the PC was the bigger problem, if one of them was.
    pub fn blame(&self) -> Option<(Blame, &'static str)> {
        /// Per hour. A few belong to loading and new places.
        const MANY_STUTTERS: f64 = 12.0;
        const MUCH_LAG: f64 = 3.0;
        let hours = self.seconds as f64 / 3600.0;
        if hours <= 0.0 {
            return None;
        }
        let stutters = self.pictures?.stutters as f64 / hours >= MANY_STUTTERS;
        let lag = self.lagged() as f64 / hours >= MUCH_LAG;
        match (stutters, lag) {
            (true, false) => Some((
                Blame::Pc,
                tr(
                    "Most bad moments came from your PC or the game, not from the connection. Lower the graphics settings, or close programs under PC.",
                ),
            )),
            (false, true) => Some((
                Blame::Connection,
                tr("Your PC ran smoothly, so the problems came from the connection."),
            )),
            (true, true) => Some((
                Blame::Both,
                tr("Both your connection and your PC had problems. Start with the connection."),
            )),
            (false, false) => None,
        }
    }

    pub fn ping_in_words(&self) -> Option<String> {
        self.ping.map(|ping| {
            if self.to_server {
                tr!("Your ping was {ping}.", ping = ms(ping))
            } else {
                tr!("Your internet answered in {ping}.", ping = ms(ping))
            }
        })
    }
}

/// Collects one session while the game runs.
pub struct Recorder {
    game: String,
    start: DateTime<Local>,
    /// Whether the measurements go to the game's own server now.
    at_server: bool,
    internet: Pings,
    server: Pings,
    lags: [usize; 3],
    last_lag: [Option<DateTime<Local>>; 3],
    last_tick: Option<DateTime<Local>>,
    hottest: Option<f64>,
    pictures: Option<Smoothness>,
    hours: BTreeMap<u8, Played>,
    /// Play that is not a whole second yet.
    rest: TimeDelta,
}

impl Recorder {
    pub fn new(game: &str, start: DateTime<Local>, at_server: bool) -> Self {
        Self {
            game: game.into(),
            start,
            at_server,
            internet: Pings::default(),
            server: Pings::default(),
            lags: [0; 3],
            last_lag: [None; 3],
            last_tick: None,
            hottest: None,
            pictures: None,
            hours: BTreeMap::new(),
            rest: TimeDelta::zero(),
        }
    }

    pub fn start(&self) -> DateTime<Local> {
        self.start
    }

    pub fn at_server(&mut self, yes: bool) {
        self.at_server = yes;
    }

    pub fn tick(&mut self, at: DateTime<Local>, tick: Tick) {
        self.count_time(at);
        let pings = if self.at_server {
            &mut self.server
        } else {
            &mut self.internet
        };
        pings.add(tick.get(Segment::Remote));
    }

    fn count_time(&mut self, at: DateTime<Local>) {
        /// A longer pause means that nothing was measured, for example while the PC slept.
        const LONGEST_STEP: TimeDelta = TimeDelta::seconds(5);
        let Some(last) = self.last_tick.replace(at) else {
            return;
        };
        let step = at - last;
        if step > TimeDelta::zero() && step <= LONGEST_STEP {
            self.rest += step;
            let seconds = self.rest.num_seconds();
            self.rest -= TimeDelta::seconds(seconds);
            self.hour(at).seconds += seconds as u32;
        }
    }

    fn hour(&mut self, at: DateTime<Local>) -> &mut Played {
        self.hours.entry(at.hour() as u8).or_default()
    }

    pub fn spike(&mut self, at: DateTime<Local>, cause: Segment) {
        let last = self.last_lag[cause as usize].replace(at);
        if last.is_none_or(|last| at - last > ONE_LAG) {
            self.lags[cause as usize] += 1;
            self.hour(at).lags[cause as usize] += 1;
        }
    }

    pub fn heat(&mut self, degrees: f64) {
        self.hottest = Some(self.hottest.map_or(degrees, |h| h.max(degrees)));
    }

    /// Of the whole game so far.
    pub fn pictures(&mut self, smoothness: Option<Smoothness>) {
        self.pictures = smoothness;
    }

    /// `None` if it was too short to say anything.
    pub fn finish(self, end: DateTime<Local>) -> Option<Session> {
        let length = end - self.start;
        let to_server = self.server.answers() > 0;
        let pings = if to_server {
            &self.server
        } else {
            &self.internet
        };
        (length >= SHORTEST).then(|| Session {
            game: self.game,
            start: self.start.timestamp(),
            seconds: length.num_seconds(),
            ping: pings.typical(),
            to_server,
            lost_percent: pings.lost_percent(),
            lags: self.lags,
            hottest: self.hottest,
            pictures: self.pictures,
            hours: self.hours,
        })
    }
}

/// Counts pings by whole milliseconds, so that a long evening needs no more memory than a short one.
#[derive(Default)]
struct Pings {
    counts: Vec<u32>,
    lost: u32,
}

impl Pings {
    const HIGHEST: usize = 2000;

    fn add(&mut self, probe: Probe) {
        match probe {
            Probe::Ms(value) => {
                let slot = (value.max(0.0) as usize).min(Self::HIGHEST);
                if self.counts.len() <= slot {
                    self.counts.resize(slot + 1, 0);
                }
                self.counts[slot] += 1;
            }
            Probe::Lost => self.lost += 1,
            Probe::Absent => {}
        }
    }

    fn answers(&self) -> u32 {
        self.counts.iter().sum()
    }

    /// Half of the pings were at most this.
    fn typical(&self) -> Option<f64> {
        let half = self.answers().div_ceil(2);
        let mut seen = 0;
        self.counts
            .iter()
            .position(|count| {
                seen += count;
                seen >= half && seen > 0
            })
            .map(|slot| slot as f64)
    }

    fn lost_percent(&self) -> f64 {
        let all = self.answers() + self.lost;
        if all == 0 {
            0.0
        } else {
            100.0 * f64::from(self.lost) / f64::from(all)
        }
    }
}

/// One session per line, so that a damaged line costs only itself.
fn path() -> Result<PathBuf> {
    sys::config_dir()
        .map(|dir| dir.join("netlane").join("sessions.jsonl"))
        .ok_or(Error::NoConfigDir)
}

/// Newest first.
pub fn load() -> Result<Vec<Session>> {
    let path = path()?;
    let bytes = match fs::read(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        read => read.map_err(Error::file("read", &path))?,
    };
    // A line with broken characters is left out like every other damaged line.
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}

fn parse(text: &str) -> Vec<Session> {
    text.lines()
        .rev()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

pub fn save(session: &Session) -> Result<()> {
    let mut sessions = load()?;
    sessions.insert(0, session.clone());
    sessions.truncate(KEEP);
    write(&sessions)
}

/// `sessions` start with the newest, and the file ends with it.
fn write(sessions: &[Session]) -> Result<()> {
    let path = path()?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(Error::file("create", dir))?;
    }
    let mut text = String::new();
    for session in sessions.iter().rev() {
        let line = serde_json::to_string(session).map_err(|source| Error::CorruptState {
            path: path.clone(),
            source,
        })?;
        text.push_str(&line);
        text.push('\n');
    }
    sys::write_atomic(&path, &text)
}

/// Removes one game from the history.
pub fn delete(session: &Session) -> Result<()> {
    let mut sessions = load()?;
    if let Some(at) = sessions.iter().position(|known| known == session) {
        sessions.remove(at);
    }
    write(&sessions)
}

pub fn delete_all() -> Result<()> {
    let path = path()?;
    match fs::remove_file(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        removed => removed.map_err(Error::file("remove", &path)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Local> {
        Local.timestamp_opt(1_800_000_000 + seconds, 0).unwrap()
    }

    fn tick(ping: Probe) -> Tick {
        Tick([Probe::Ms(1.0), Probe::Ms(2.0), ping])
    }

    #[test]
    fn tells_the_internet_from_the_pc() {
        let session = |stutters: usize, lags: usize| {
            let mut recorder = Recorder::new("Game", at(0), true);
            for number in 0..lags {
                recorder.spike(at(number as i64 * 60), Segment::Isp);
            }
            recorder.pictures(Some(Smoothness {
                average: 92.4,
                low: 61.2,
                stutters,
            }));
            recorder.finish(at(3600)).unwrap()
        };
        let bad_pc = session(40, 1);
        assert_eq!(bad_pc.blame().unwrap().0, Blame::Pc);
        assert_eq!(
            bad_pc.fps_in_words().unwrap(),
            "92 FPS on average, 61 in the slowest moments, 40 stutters."
        );
        assert_eq!(session(2, 9).blame().unwrap().0, Blame::Connection);
        assert_eq!(session(40, 9).blame().unwrap().0, Blame::Both);
        assert_eq!(session(2, 1).blame(), None);
    }

    #[test]
    fn tells_what_the_evening_was_like() {
        let mut recorder = Recorder::new("Game", at(0), false);
        recorder.tick(at(0), tick(Probe::Ms(300.0)));
        recorder.at_server(true);
        for ping in [20.0, 21.0, 20.4, 90.0] {
            recorder.tick(at(1), tick(Probe::Ms(ping)));
        }
        recorder.tick(at(1), tick(Probe::Lost));
        for second in [100, 101, 105, 114, 130] {
            recorder.spike(at(second), Segment::Isp);
        }
        recorder.spike(at(131), Segment::Lan);
        recorder.heat(70.0);
        recorder.heat(83.0);
        recorder.heat(60.0);
        let session = recorder.finish(at(4350)).unwrap();
        assert_eq!(session.length(), "1 h 12 min");
        assert_eq!(session.ping_in_words().unwrap(), "Your ping was 20 ms.");
        assert_eq!(session.lost_percent, 20.0);
        assert_eq!(session.lags, [1, 2, 0], "lag within seconds counts once");
        assert_eq!(
            session.lag_in_words(),
            "Your game lagged 3 times, mostly because of your internet."
        );
        assert_eq!(session.hottest, Some(83.0));
    }

    #[test]
    fn a_game_without_a_known_server_shows_the_internet() {
        let mut recorder = Recorder::new("Game", at(0), false);
        recorder.tick(at(0), tick(Probe::Ms(19.0)));
        let session = recorder.finish(at(600)).unwrap();
        assert_eq!(
            session.ping_in_words().unwrap(),
            "Your internet answered in 19 ms."
        );
        assert_eq!(session.lag_in_words(), tr("Your game didn't lag."));
        assert_eq!(session.length(), "10 min");
    }

    #[test]
    fn a_short_start_is_no_session() {
        assert_eq!(Recorder::new("Game", at(0), true).finish(at(90)), None);
        let silent = Recorder::new("Game", at(0), true).finish(at(120)).unwrap();
        assert_eq!(silent.ping, None);
    }

    #[test]
    fn play_and_lag_are_kept_by_hour_of_the_day() {
        // Ten minutes, half of them before a full hour.
        let full_hour = at(0).timestamp() / 3600 * 3600 + 3600 - 1_800_000_000;
        let mut recorder = Recorder::new("Game", at(full_hour - 300), true);
        for half_second in 0..1200 {
            let time = at(full_hour - 300) + TimeDelta::milliseconds(half_second * 500);
            recorder.tick(time, tick(Probe::Ms(20.0)));
        }
        recorder.spike(at(full_hour - 60), Segment::Isp);
        recorder.spike(at(full_hour + 60), Segment::Isp);
        recorder.spike(at(full_hour + 90), Segment::Lan);
        // The PC slept for an hour.
        recorder.tick(at(full_hour + 4000), tick(Probe::Ms(20.0)));
        let session = recorder.finish(at(full_hour + 4000)).unwrap();
        let hours: Vec<&Played> = session.hours.values().collect();
        let seconds: u32 = hours.iter().map(|h| h.seconds).sum();
        assert_eq!(hours.len(), 2);
        assert!((598..=600).contains(&seconds), "{seconds}");
        let hour = |second| session.hours[&(at(second).hour() as u8)];
        assert_eq!(hour(full_hour - 1).lags, [0, 1, 0]);
        assert_eq!(hour(full_hour).lags, [1, 1, 0]);
    }

    #[test]
    fn games_from_older_versions_can_still_be_read() {
        let old = r#"{"game":"G","start":1800000000,"seconds":600,"ping":20.0,"to_server":true,"lost_percent":0.0,"lags":[0,1,0],"hottest":null}"#;
        let sessions = parse(old);
        assert!(sessions.len() == 1 && sessions[0].hours.is_empty());
    }

    #[test]
    fn a_damaged_line_costs_only_itself() {
        let session = Recorder::new("Game", at(0), true).finish(at(300)).unwrap();
        let line = serde_json::to_string(&session).unwrap();
        let text = format!("{line}\n{{\"game\":\n{line}\n");
        assert_eq!(parse(&text), [session.clone(), session]);
    }
}
