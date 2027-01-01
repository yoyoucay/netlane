//! At which hours of the day it lags, put together from many games.

use std::ops::AddAssign;

use chrono::{DateTime, Local, TimeDelta};
use serde::{Deserialize, Serialize};

use crate::{analysis::Segment, session::Session};

/// Older games say little: providers and servers change.
const DAYS: i64 = 30;
/// Less play than this in an hour of the day is chance.
const ENOUGH_SECONDS: u32 = 15 * 60;
/// Hours of the day that have to be known before netlane compares them.
const ENOUGH_HOURS: usize = 3;

/// Play within one hour of the day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    pub seconds: u32,
    /// How often it lagged, by the place that caused it.
    pub lags: [usize; 3],
}

impl AddAssign for Played {
    fn add_assign(&mut self, other: Self) {
        self.seconds += other.seconds;
        for (sum, lags) in self.lags.iter_mut().zip(other.lags) {
            *sum += lags;
        }
    }
}

impl Played {
    pub fn is_known(&self) -> bool {
        self.seconds >= ENOUGH_SECONDS
    }

    pub fn lagged(&self) -> usize {
        self.lags.iter().sum()
    }

    /// How often it lags in an hour of play.
    pub fn per_hour(&self) -> f64 {
        if self.seconds == 0 {
            return 0.0;
        }
        self.lagged() as f64 * 3600.0 / f64::from(self.seconds)
    }

    /// "your internet", or nothing if it never lagged.
    pub fn cause(&self) -> Option<&'static str> {
        self.main_cause().map(|segment| match segment {
            Segment::Lan => "your home network",
            Segment::Isp => "your internet",
            Segment::Remote => "the game server or the way to it",
        })
    }

    fn main_cause(&self) -> Option<Segment> {
        Segment::ALL
            .into_iter()
            // The nearest place wins a tie, because the player can do most about it.
            .rev()
            .max_by_key(|&segment| self.lags[segment as usize])
            .filter(|&segment| self.lags[segment as usize] > 0)
    }
}

/// The last weeks, folded into one day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Day {
    pub hours: [Played; 24],
}

/// Hours next to each other. It can go past midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    from: usize,
    length: usize,
}

impl Stretch {
    pub fn contains(&self, hour: usize) -> bool {
        (hour + 24 - self.from) % 24 < self.length
    }

    /// "19:00 to 22:00"
    fn in_words(self) -> String {
        let end = (self.from + self.length) % 24;
        format!("{:02}:00 to {end:02}:00", self.from)
    }
}

impl Day {
    pub fn of(sessions: &[Session], now: DateTime<Local>) -> Self {
        let since = now - TimeDelta::days(DAYS);
        let mut day = Self::default();
        for session in sessions {
            if session.start().is_some_and(|start| start >= since) {
                for (hour, played) in &session.hours {
                    if let Some(sum) = day.hours.get_mut(usize::from(*hour)) {
                        *sum += *played;
                    }
                }
            }
        }
        day
    }

    pub fn is_known(&self) -> bool {
        self.hours.iter().filter(|h| h.is_known()).count() >= ENOUGH_HOURS
    }

    fn sum(&self, wanted: impl Fn(usize) -> bool) -> Played {
        let mut sum = Played::default();
        for (hour, played) in self.hours.iter().enumerate() {
            if played.is_known() && wanted(hour) {
                sum += *played;
            }
        }
        sum
    }

    /// The hours around the worst one, if they clearly stand out from the others.
    pub fn worst(&self) -> Option<Stretch> {
        const OFTEN: f64 = 2.0;
        const CLEARLY_MORE: f64 = 2.5;
        /// One bad moment is no pattern.
        const PROOF: usize = 3;
        let rate = |hour: usize| {
            let played = self.hours[hour % 24];
            if played.is_known() {
                played.per_hour()
            } else {
                -1.0
            }
        };
        let peak = (0..24).max_by(|&a, &b| rate(a).total_cmp(&rate(b)))?;
        let belongs = |hour: usize| rate(hour) >= rate(peak) / 2.0;
        let before = (1..24).take_while(|n| belongs(peak + 24 - n)).count();
        let after = (1..24 - before).take_while(|n| belongs(peak + n)).count();
        let stretch = Stretch {
            from: (peak + 24 - before) % 24,
            length: 1 + before + after,
        };
        let inside = self.sum(|hour| stretch.contains(hour));
        let outside = self.sum(|hour| !stretch.contains(hour));
        let stands_out = outside.is_known()
            && inside.lagged() >= PROOF
            && inside.per_hour() >= OFTEN
            && inside.per_hour() >= outside.per_hour() * CLEARLY_MORE;
        stands_out.then_some(stretch)
    }

    /// The answer in words, and whether all is fine.
    pub fn in_words(&self) -> (String, bool) {
        const RARELY: f64 = 1.0;
        if !self.is_known() {
            let text = "Play at a few different times of the day. Then you see here when it lags.";
            return (text.into(), true);
        }
        let all = self.sum(|_| true);
        if let Some(worst) = self.worst() {
            let inside = self.sum(|hour| worst.contains(hour));
            let outside = self.sum(|hour| !worst.contains(hour));
            let text = format!(
                "It lags most from {}: {}, mostly because of {}. At other times {}. {}",
                worst.in_words(),
                often(inside.per_hour()),
                inside.cause().unwrap_or("something unknown"),
                often(outside.per_hour()),
                match inside.main_cause() {
                    Some(Segment::Lan) =>
                        "Somebody at home may use the line then. Pause big downloads, or use a network cable.",
                    Some(Segment::Isp) =>
                        "Often too many people near you are online then. Show this to your internet provider.",
                    Some(Segment::Remote) | None =>
                        "The servers may be full then. Try another server in the game.",
                }
            );
            return (text, false);
        }
        match all.cause() {
            Some(cause) if all.per_hour() >= RARELY => {
                let often = often(all.per_hour());
                let text = format!(
                    "The time of the day makes no difference: it lags {often}, mostly because of {cause}."
                );
                (text, false)
            }
            _ => (
                "It hardly ever lags, whatever the time of the day.".into(),
                true,
            ),
        }
    }
}

fn often(per_hour: f64) -> String {
    match per_hour {
        0.0 => "never".into(),
        rate if rate < 0.75 => "less than once an hour".into(),
        rate if rate < 1.5 => "about once an hour".into(),
        rate => format!("about {rate:.0} times an hour"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(minutes: u32, lags: [usize; 3]) -> Played {
        Played {
            seconds: minutes * 60,
            lags,
        }
    }

    fn day(hours: &[(usize, Played)]) -> Day {
        let mut day = Day::default();
        for &(hour, played) in hours {
            day.hours[hour] = played;
        }
        day
    }

    #[test]
    fn finds_the_bad_evening_even_past_midnight() {
        let day = day(&[
            (10, played(60, [0, 0, 0])),
            (15, played(90, [0, 1, 0])),
            (22, played(60, [0, 5, 0])),
            (23, played(60, [1, 8, 0])),
            (0, played(30, [0, 3, 0])),
        ]);
        let worst = day.worst();
        assert_eq!(
            worst,
            Some(Stretch {
                from: 22,
                length: 3
            })
        );
        assert!(worst.is_some_and(|w| w.contains(0) && !w.contains(1) && !w.contains(21)));
        let (text, fine) = day.in_words();
        assert!(!fine && text.contains("22:00 to 01:00"), "{text}");
        assert!(text.contains("your internet provider"), "{text}");
        assert!(text.contains("less than once an hour"), "{text}");
    }

    #[test]
    fn a_single_bad_moment_is_no_pattern() {
        let quiet = played(60, [0, 0, 0]);
        let day = day(&[(10, quiet), (15, quiet), (20, played(20, [0, 1, 0]))]);
        assert_eq!(day.worst(), None);
        assert!(day.in_words().0.starts_with("It hardly ever lags"));
    }

    #[test]
    fn lag_at_all_times_is_not_blamed_on_an_hour() {
        let bad = played(60, [0, 0, 6]);
        let (text, fine) = day(&[(10, bad), (15, bad), (20, bad)]).in_words();
        assert!(!fine && text.contains("no difference"), "{text}");
        assert!(text.contains("about 6 times an hour"), "{text}");
    }

    #[test]
    fn says_nothing_without_enough_play() {
        let short = played(5, [0, 9, 0]);
        let day = day(&[
            (10, short),
            (15, short),
            (20, short),
            (21, played(60, [0; 3])),
        ]);
        assert!(!day.is_known() && day.in_words().0.starts_with("Play at a few"));
    }
}
