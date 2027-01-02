//! Compares the last seven days with the seven before them.

use chrono::{DateTime, Local};

use crate::{
    analysis::times,
    daytime::Played,
    i18n::tr,
    session::{self, Session},
};

const DAYS: i64 = 7;
/// Less play than this says nothing about a whole week.
const ENOUGH_SECONDS: u32 = 60 * 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Week {
    now: Played,
    before: Played,
}

impl Week {
    pub fn of(sessions: &[Session], now: DateTime<Local>) -> Self {
        let mut week = Self::default();
        for session in sessions {
            let Some(start) = session.start() else {
                continue;
            };
            let days = (now - start).num_days();
            if start > now {
                continue;
            } else if days < DAYS {
                week.now += session.played();
            } else if days < 2 * DAYS {
                week.before += session.played();
            }
        }
        week
    }

    /// For example "You played 12 h 5 min and it lagged 4 times."
    pub fn in_words(&self) -> String {
        let length = session::length(i64::from(self.now.seconds));
        match (self.now.seconds, self.now.lagged()) {
            (0, _) => tr("You haven't played in the last 7 days.").into(),
            (_, 0) => tr!("You played {length} without lag.", length = length),
            (_, lags) => tr!(
                "You played {length}, and it lagged {times}.",
                length = length,
                times = times(lags)
            ),
        }
    }

    /// Whether it got better, if both weeks say enough. The second value is false if it got worse.
    pub fn compared(&self) -> Option<(&'static str, bool)> {
        /// Of lag per hour. Smaller steps are chance.
        const CLEARLY: f64 = 1.5;
        const AT_LEAST: f64 = 0.5;
        if self.now.seconds < ENOUGH_SECONDS || self.before.seconds < ENOUGH_SECONDS {
            return None;
        }
        let (now, before) = (self.now.per_hour(), self.before.per_hour());
        Some(if now > before * CLEARLY && now - before >= AT_LEAST {
            (tr("That's more lag per hour than the week before."), false)
        } else if before > now * CLEARLY && before - now >= AT_LEAST {
            (tr("That's less lag per hour than the week before."), true)
        } else {
            (
                tr("That's about as much lag per hour as the week before."),
                true,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week(now: (u32, usize), before: (u32, usize)) -> Week {
        let played = |(minutes, lags): (u32, usize)| Played {
            seconds: minutes * 60,
            lags: [0, lags, 0],
        };
        Week {
            now: played(now),
            before: played(before),
        }
    }

    #[test]
    fn tells_how_the_week_was() {
        assert_eq!(
            week((725, 4), (0, 0)).in_words(),
            "You played 12 h 5 min, and it lagged 4 times."
        );
        assert_eq!(
            week((60, 0), (0, 0)).in_words(),
            "You played 1 h without lag."
        );
        assert!(week((0, 0), (90, 2)).in_words().contains("haven't played"));
    }

    #[test]
    fn compares_only_what_says_enough() {
        let better = |now, before| week(now, before).compared().map(|(_, better)| better);
        assert_eq!(better((600, 2), (600, 20)), Some(true));
        assert_eq!(better((600, 20), (600, 2)), Some(false));
        assert!(
            week((600, 10), (600, 11))
                .compared()
                .is_some_and(|(text, _)| text.contains("about as much"))
        );
        // Twice as often, but still hardly ever.
        assert_eq!(better((600, 2), (600, 1)), Some(true));
        assert_eq!(better((30, 9), (600, 1)), None);
    }
}
