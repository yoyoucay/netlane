//! Results of tests, kept so that the next one can be compared, also after a restart.

use std::{fs, io, path::PathBuf};

use chrono::{DateTime, Local, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};

use crate::{
    analysis::{Segment, ms, times},
    diagnose::Report,
    error::{Error, Result},
    i18n::tr,
    sys,
};

const KEEP: usize = 50;
/// Connections change, so an older test says nothing about what has just been changed.
const COMPARABLE: TimeDelta = TimeDelta::days(14);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    /// Seconds since 1970.
    at: i64,
    /// Empty if only the internet connection was tested.
    pub game: String,
    target: String,
    pub to_server: bool,
    pub vpn: Option<String>,
    pub ping: f64,
    pub lost_percent: f64,
    /// How often it lagged during the test.
    pub lags: usize,
}

fn lag(count: usize) -> String {
    match count {
        0 => tr("no lag").into(),
        count => tr!("lagged {times}", times = times(count)),
    }
}

impl Trial {
    /// `None` if nothing answered.
    pub fn of(game: &str, report: &Report, at: DateTime<Local>) -> Option<Self> {
        let server = report.idle.summary(Segment::Remote)?;
        Some(Self {
            at: at.timestamp(),
            game: game.into(),
            target: report.target.clone(),
            to_server: report.to_server,
            vpn: report.path.vpn.clone(),
            ping: server.median,
            lost_percent: server.loss_pct,
            lags: Segment::ALL
                .into_iter()
                .map(|s| report.idle.spikes(s))
                .sum(),
        })
    }

    pub fn at(&self) -> Option<DateTime<Local>> {
        Local.timestamp_opt(self.at, 0).earliest()
    }

    /// The newest of the earlier tests that can be compared, and how this one differs from it.
    /// `earlier` starts with the newest.
    pub fn compare_with_last<'a>(&self, earlier: &'a [Self]) -> Option<(&'a Self, String)> {
        earlier
            .iter()
            .take_while(|trial| self.at - trial.at <= COMPARABLE.num_seconds())
            .find_map(|trial| Some((trial, self.compare(trial)?)))
    }

    fn compare(&self, before: &Self) -> Option<String> {
        match (&before.vpn, &self.vpn) {
            (None, Some(vpn)) => self.compare_vpn(vpn, self, before),
            (Some(vpn), None) => self.compare_vpn(vpn, before, self),
            // Two servers cannot be compared, so another target gives nothing.
            _ => (self.target == before.target).then(|| {
                tr!(
                    "Ping: {before} before, {now} now. Lag: {lag_before} before, {lag_now} now.",
                    before = ms(before.ping),
                    now = ms(self.ping),
                    lag_before = times(before.lags),
                    lag_now = times(self.lags)
                )
            }),
        }
    }

    /// Games often connect to another server when a VPN is switched, so the same game is enough.
    fn compare_vpn(&self, vpn: &str, with: &Self, without: &Self) -> Option<String> {
        const NOTICEABLE_MS: f64 = 5.0;
        const NOTICEABLE_LAG: usize = 2;
        if with.game != without.game || with.to_server != without.to_server {
            return None;
        }
        let better = if with.lags.abs_diff(without.lags) >= NOTICEABLE_LAG {
            Some(with.lags < without.lags)
        } else if (with.ping - without.ping).abs() >= NOTICEABLE_MS {
            Some(with.ping < without.ping)
        } else {
            None
        };
        let advice = match better {
            Some(true) => tr("Your connection is better with the VPN on."),
            Some(false) => tr("Your connection is better with the VPN off."),
            None => tr("The VPN makes no clear difference."),
        };
        Some(tr!(
            "With {vpn}: ping {ping_on}, {lag_on}. Without: ping {ping_off}, {lag_off}. {advice}",
            vpn = vpn,
            ping_on = ms(with.ping),
            lag_on = lag(with.lags),
            ping_off = ms(without.ping),
            lag_off = lag(without.lags),
            advice = advice
        ))
    }
}

fn path() -> Result<PathBuf> {
    sys::config_dir()
        .map(|dir| dir.join("netlane").join("tests.jsonl"))
        .ok_or(Error::NoConfigDir)
}

/// Newest first. Damaged lines are left out.
pub fn load() -> Result<Vec<Trial>> {
    let path = path()?;
    match fs::read(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read
            .map(|bytes| parse(&String::from_utf8_lossy(&bytes)))
            .map_err(Error::file("read", &path)),
    }
}

fn parse(text: &str) -> Vec<Trial> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Adds the newest one and returns all.
pub fn save(trial: Trial) -> Result<Vec<Trial>> {
    let mut trials = load()?;
    trials.insert(0, trial);
    trials.truncate(KEEP);
    let path = path()?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(Error::file("create", dir))?;
    }
    let mut text = String::new();
    for trial in &trials {
        let line = serde_json::to_string(trial).map_err(|source| Error::CorruptState {
            path: path.clone(),
            source,
        })?;
        text.push_str(&line);
        text.push('\n');
    }
    sys::write_atomic(&path, &text)?;
    Ok(trials)
}

pub fn delete_all() -> Result<()> {
    let path = path()?;
    match fs::remove_file(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed.map_err(Error::file("remove", &path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trial(game: &str, target: &str, vpn: Option<&str>, ping: f64, lags: usize) -> Trial {
        Trial {
            at: 1_800_000_000,
            game: game.into(),
            target: target.into(),
            to_server: true,
            vpn: vpn.map(Into::into),
            ping,
            lost_percent: 0.0,
            lags,
        }
    }

    #[test]
    fn only_tests_of_the_same_server_are_compared() {
        let before = trial("a", "a", None, 48.0, 6);
        assert_eq!(
            trial("a", "a", None, 31.0, 1).compare(&before).as_deref(),
            Some("Ping: 48 ms before, 31 ms now. Lag: 6 times before, 1 time now.")
        );
        assert_eq!(trial("a", "b", None, 31.0, 1).compare(&before), None);
    }

    #[test]
    fn tells_whether_the_vpn_is_worth_it() {
        let with = |ping, lags| trial("a", "x", Some("Cloudflare WARP"), ping, lags);
        let without = |ping, lags| trial("a", "y", None, ping, lags);
        assert_eq!(
            with(14.0, 0).compare(&without(3.0, 0)).as_deref(),
            Some(
                "With Cloudflare WARP: ping 14 ms, no lag. Without: ping 3 ms, no lag. Your connection is better with the VPN off."
            )
        );
        let ends = |a: Trial, b: Trial, end: &str| {
            assert!(
                a.compare(&b).is_some_and(|text| text.ends_with(end)),
                "{end}"
            );
        };
        ends(without(30.0, 9), with(38.0, 1), "with the VPN on.");
        ends(without(30.0, 1), with(32.0, 0), "no clear difference.");
        assert_eq!(trial("b", "y", None, 3.0, 0).compare(&with(9.0, 0)), None);
    }

    #[test]
    fn finds_the_newest_test_that_can_be_compared() {
        let now = trial("a", "a", None, 30.0, 0);
        let other = trial("b", "b", None, 30.0, 0);
        let same = trial("a", "a", None, 50.0, 3);
        let earlier = [other, same.clone()];
        let found = now.compare_with_last(&earlier);
        assert_eq!(found.map(|(trial, _)| trial), Some(&same));
        let old = Trial {
            at: now.at - 20 * 86_400,
            ..same
        };
        assert_eq!(now.compare_with_last(&[old]), None);
    }

    #[test]
    fn a_damaged_line_costs_only_itself() {
        let line = serde_json::to_string(&trial("a", "a", None, 1.0, 0)).unwrap_or_default();
        assert_eq!(parse(&format!("{line}\nnonsense\n\n{line}\n")).len(), 2);
    }
}
