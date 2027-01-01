//! Decides when the player should be told about lag or heat during a game.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{analysis::Segment, i18n::tr};

/// One spike can happen on any line. This many from the same place are felt as lag.
const SPIKES: usize = 3;
const WINDOW: Duration = Duration::from_secs(60);
/// A short peak is normal, and the card needs a while to warm up.
const HOT_FOR: Duration = Duration::from_secs(30);
const BETWEEN_ANY: Duration = Duration::from_secs(60);
const BETWEEN_SAME: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    pub title: &'static str,
    pub text: String,
}

#[derive(Default)]
pub struct Alerts {
    spikes: VecDeque<(Instant, Segment)>,
    /// Since when the card has been hot, and how hot it is now.
    hot: Option<(Instant, f64)>,
    last: Option<Instant>,
    /// When each cause was last named: the segments in order, then heat.
    named: [Option<Instant>; 4],
}

impl Alerts {
    pub fn spike(&mut self, at: Instant, cause: Segment) {
        self.spikes.push_back((at, cause));
    }

    /// Changing the game or zone also changes the server, and old spikes say nothing about it.
    pub fn new_server(&mut self) {
        self.spikes.clear();
    }

    /// `hot` is the temperature if the card is too hot, else `None`.
    pub fn heat(&mut self, at: Instant, hot: Option<f64>) {
        self.hot = hot.map(|degrees| (self.hot.map_or(at, |(since, _)| since), degrees));
    }

    /// The message to show now, if any. Call it regularly.
    pub fn due(&mut self, now: Instant) -> Option<Alert> {
        let old = |at: Instant, limit| now.saturating_duration_since(at) >= limit;
        while self.spikes.front().is_some_and(|&(at, _)| old(at, WINDOW)) {
            self.spikes.pop_front();
        }
        if self.last.is_some_and(|at| !old(at, BETWEEN_ANY)) {
            return None;
        }
        let count = |segment| self.spikes.iter().filter(|(_, s)| *s == segment).count();
        let lag = Segment::ALL
            .into_iter()
            .map(|segment| (count(segment), segment))
            // The nearest place wins a tie, because the player can do most about it.
            .rev()
            .max_by_key(|(count, _)| *count)
            .filter(|(count, _)| *count >= SPIKES)
            .map(|(_, segment)| (segment as usize, lag_alert(segment)));
        let heat = self
            .hot
            .filter(|&(since, _)| old(since, HOT_FOR))
            .map(|(_, degrees)| (Segment::ALL.len(), heat_alert(degrees)));
        let (cause, alert) = [lag, heat]
            .into_iter()
            .flatten()
            .find(|(cause, _)| self.named[*cause].is_none_or(|at| old(at, BETWEEN_SAME)))?;
        self.named[cause] = Some(now);
        self.last = Some(now);
        Some(alert)
    }
}

fn lag_alert(cause: Segment) -> Alert {
    let (title, text) = match cause {
        Segment::Lan => (
            tr("Lag from your home network"),
            tr(
                "Move closer to your router or use a cable. If the lag continues, restart your router.",
            ),
        ),
        Segment::Isp => (
            tr("Lag from your internet connection"),
            tr("Pause downloads and videos, including on other devices."),
        ),
        Segment::Remote => (
            tr("Lag from the game server"),
            tr("Your home network and internet look fine. Choose another server in the game."),
        ),
    };
    Alert {
        title,
        text: text.into(),
    }
}

fn heat_alert(degrees: f64) -> Alert {
    Alert {
        title: tr("Your graphics card is hot"),
        text: tr!(
            "It's at {degrees} °C. Set an FPS limit in the game to cool it down.",
            degrees = format!("{degrees:.0}")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn names_the_place_that_causes_most_lag() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        for (second, cause) in [
            (0, Segment::Remote),
            (1, Segment::Isp),
            (2, Segment::Isp),
            (3, Segment::Remote),
        ] {
            alerts.spike(after(start, second), cause);
            assert_eq!(alerts.due(after(start, second)), None);
        }
        alerts.spike(after(start, 4), Segment::Isp);
        let alert = alerts.due(after(start, 4));
        assert_eq!(
            alert.map(|a| a.title),
            Some("Lag from your internet connection")
        );
    }

    #[test]
    fn spread_out_spikes_and_those_of_another_server_do_not_count() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        for second in [0, 40, 80, 120] {
            alerts.spike(after(start, second), Segment::Lan);
            assert_eq!(alerts.due(after(start, second)), None);
        }
        alerts.new_server();
        alerts.spike(after(start, 121), Segment::Lan);
        assert_eq!(alerts.due(after(start, 121)), None);
    }

    #[test]
    fn messages_keep_their_distance() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut sent = Vec::new();
        for second in 0..600 {
            let now = after(start, second);
            alerts.spike(now, Segment::Lan);
            alerts.heat(now, Some(99.0));
            if let Some(alert) = alerts.due(now) {
                sent.push((second, alert.title));
            }
        }
        let (lag, heat) = ("Lag from your home network", "Your graphics card is hot");
        assert_eq!(sent, [(2, lag), (62, heat), (302, lag), (362, heat)]);
    }

    #[test]
    fn a_short_peak_is_not_reported() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        alerts.heat(start, Some(97.0));
        alerts.heat(after(start, 20), None);
        alerts.heat(after(start, 25), Some(97.0));
        assert_eq!(alerts.due(after(start, 40)), None);
        alerts.heat(after(start, 56), Some(96.0));
        assert!(alerts.due(after(start, 56)).is_some());
        alerts.heat(after(start, 57), None);
        assert_eq!(alerts.due(after(start, 900)), None);
    }
}
