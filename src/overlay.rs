//! What the small window above the game shows. The window itself is in `sys`.

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::{
    analysis::{ms, times},
    glance::LAGS_A_LOT,
    gpu::Heat,
    i18n::tr,
    session,
    verdict::Quality,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stat {
    Ping,
    Lag,
    CardTemperature,
    CardUse,
    Processor,
    Memory,
    Played,
    Clock,
}

impl Stat {
    /// In the order in which they are shown.
    pub const ALL: [Self; 8] = [
        Self::Ping,
        Self::Lag,
        Self::CardTemperature,
        Self::CardUse,
        Self::Processor,
        Self::Memory,
        Self::Played,
        Self::Clock,
    ];

    /// For the settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ping => tr("Ping"),
            Self::Lag => tr("Lag in the last minute"),
            Self::CardTemperature => tr("Graphics card temperature"),
            Self::CardUse => tr("Graphics card use"),
            Self::Processor => tr("Processor use"),
            Self::Memory => tr("Memory use"),
            Self::Played => tr("Play time"),
            Self::Clock => tr("Clock"),
        }
    }

    /// Whether the use of this PC has to be measured for it.
    fn needs_usage(self) -> bool {
        matches!(
            self,
            Self::CardTemperature | Self::CardUse | Self::Processor | Self::Memory
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::TopLeft => tr("Top left"),
            Self::TopRight => tr("Top right"),
            Self::BottomLeft => tr("Bottom left"),
            Self::BottomRight => tr("Bottom right"),
        }
    }

    /// Where a window of `size` goes inside `area`, which is left, top, right, bottom.
    pub fn place(self, area: [i32; 4], size: [i32; 2], margin: i32) -> [i32; 2] {
        let [left, top, right, bottom] = area;
        let x = match self {
            Self::TopLeft | Self::BottomLeft => left + margin,
            Self::TopRight | Self::BottomRight => right - margin - size[0],
        };
        let y = match self {
            Self::TopLeft | Self::TopRight => top + margin,
            Self::BottomLeft | Self::BottomRight => bottom - margin - size[1],
        };
        [x, y]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => tr("Small"),
            Self::Medium => tr("Medium"),
            Self::Large => tr("Large"),
        }
    }

    /// Height of the text in pixels, on a screen without scaling.
    pub fn text_height(self) -> i32 {
        match self {
            Self::Small => 15,
            Self::Medium => 19,
            Self::Large => 26,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    /// Also while another program is in front, for example right after netlane was closed.
    GameOpen,
    GameInFront,
}

impl When {
    pub const ALL: [Self; 2] = [Self::GameOpen, Self::GameInFront];

    pub fn name(self) -> &'static str {
        match self {
            Self::GameOpen => tr("While the game is open"),
            Self::GameInFront => tr("Only while the game is in front"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    /// Off until the player wants it: nobody can test it with every anti-cheat system.
    pub on: bool,
    pub stats: Vec<Stat>,
    pub when: When,
    pub corner: Corner,
    pub size: Size,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            on: false,
            stats: vec![Stat::Ping, Stat::Lag, Stat::CardTemperature, Stat::CardUse],
            when: When::GameOpen,
            corner: Corner::TopLeft,
            size: Size::Medium,
        }
    }
}

impl Form {
    pub fn toggle(&mut self, stat: Stat) {
        if self.stats.contains(&stat) {
            self.stats.retain(|known| *known != stat);
        } else {
            self.stats.push(stat);
        }
    }

    pub fn needs_usage(&self) -> bool {
        self.on && self.stats.iter().any(|stat| stat.needs_usage())
    }
}

/// `None` is not known, or not known yet.
#[derive(Debug, Clone, Default)]
pub struct Values {
    /// NaN if the last one was lost.
    pub ping: Option<f64>,
    /// False while the game hides its server and the internet is measured instead.
    pub to_server: bool,
    /// In the last minute.
    pub lagged: usize,
    pub temperature: Option<(f64, Option<Heat>)>,
    pub card: Option<f64>,
    pub processor: Option<f64>,
    pub memory: Option<f64>,
    pub since: Option<DateTime<Local>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Slow,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub label: &'static str,
    pub value: String,
    pub tone: Tone,
}

pub fn lines(form: &Form, values: &Values, now: DateTime<Local>) -> Vec<Line> {
    Stat::ALL
        .into_iter()
        .filter(|stat| form.stats.contains(stat))
        .map(|stat| line(stat, values, now))
        .collect()
}

fn line(stat: Stat, values: &Values, now: DateTime<Local>) -> Line {
    const MEMORY_ALMOST_FULL: f64 = 90.0;
    let percent = |label, value: Option<f64>, almost_full: f64| Line {
        label,
        value: value.map_or_else(|| "-".into(), |v| format!("{v:.0}%")),
        tone: if value.is_some_and(|v| v >= almost_full) {
            Tone::Slow
        } else {
            Tone::Plain
        },
    };
    match stat {
        Stat::Ping => Line {
            label: if values.to_server {
                tr("Ping")
            } else {
                tr("Internet")
            },
            value: match values.ping {
                Some(ping) if ping.is_nan() => tr("lost").into(),
                Some(ping) => ms(ping),
                None => "-".into(),
            },
            tone: match values.ping.map(Quality::of) {
                Some(Quality::Good) => Tone::Good,
                Some(Quality::Slow) => Tone::Slow,
                Some(Quality::Bad) => Tone::Bad,
                None => Tone::Plain,
            },
        },
        Stat::Lag => Line {
            label: tr("Lag"),
            value: match values.lagged {
                0 => tr("none").into(),
                count => times(count),
            },
            tone: match values.lagged {
                0 => Tone::Good,
                count if count < LAGS_A_LOT => Tone::Slow,
                _ => Tone::Bad,
            },
        },
        Stat::CardTemperature => Line {
            label: tr("Temperature"),
            value: values
                .temperature
                .map_or_else(|| "-".into(), |(degrees, _)| format!("{degrees:.0} °C")),
            tone: match values.temperature.and_then(|(_, heat)| heat) {
                Some(Heat::Cool) => Tone::Good,
                Some(Heat::Warm) => Tone::Slow,
                Some(Heat::Hot) => Tone::Bad,
                None => Tone::Plain,
            },
        },
        // A game that uses the whole card or processor is no problem by itself.
        Stat::CardUse => percent(tr("Graphics"), values.card, f64::INFINITY),
        Stat::Processor => percent(tr("Processor"), values.processor, f64::INFINITY),
        Stat::Memory => percent(tr("Memory"), values.memory, MEMORY_ALMOST_FULL),
        Stat::Played => Line {
            label: tr("Played"),
            value: values.since.map_or_else(
                || "-".into(),
                |since| session::length((now - since).num_seconds()),
            ),
            tone: Tone::Plain,
        },
        Stat::Clock => Line {
            label: tr("Time"),
            value: now.format("%H:%M").to_string(),
            tone: Tone::Plain,
        },
    }
}

/// Everything the window needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub lines: Vec<Line>,
    pub corner: Corner,
    pub size: Size,
    pub when: When,
    /// The programs of the game.
    pub programs: Vec<String>,
    /// Also shows it while netlane is in front, so that the player sees what they choose.
    pub preview: bool,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use chrono::{TimeDelta, TimeZone};

    use super::*;

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2027, 1, 2, hour, minute, 0).unwrap()
    }

    #[test]
    fn shows_what_was_chosen_in_a_fixed_order() {
        let mut form = Form {
            stats: vec![Stat::Clock, Stat::Ping],
            ..Form::default()
        };
        form.toggle(Stat::Lag);
        let values = Values {
            ping: Some(16.2),
            to_server: true,
            lagged: 3,
            ..Values::default()
        };
        let shown: Vec<_> = lines(&form, &values, at(21, 5))
            .into_iter()
            .map(|l| (l.label, l.value, l.tone))
            .collect();
        assert_eq!(
            shown,
            [
                ("Ping", "16 ms".into(), Tone::Good),
                ("Lag", "3 times".into(), Tone::Bad),
                ("Time", "21:05".into(), Tone::Plain),
            ]
        );
        form.toggle(Stat::Lag);
        assert_eq!(form.stats, [Stat::Clock, Stat::Ping]);
    }

    #[test]
    fn says_what_is_measured_and_what_is_not_known() {
        let values = Values {
            ping: Some(f64::NAN),
            since: Some(at(20, 0)),
            memory: Some(93.0),
            ..Values::default()
        };
        let form = Form {
            stats: Stat::ALL.into(),
            ..Form::default()
        };
        let shown = lines(&form, &values, at(20, 0) + TimeDelta::minutes(72));
        assert_eq!(
            (shown[0].label, shown[0].value.as_str()),
            ("Internet", "lost")
        );
        assert_eq!(shown[0].tone, Tone::Bad);
        assert_eq!(shown[2].value, "-");
        assert_eq!(
            (shown[5].value.as_str(), shown[5].tone),
            ("93%", Tone::Slow)
        );
        assert_eq!(shown[6].value, "1 h 12 min");
    }

    #[test]
    fn stays_inside_the_screen_in_every_corner() {
        // The second screen of two, with the bar of Windows at the bottom.
        let area = [1920, 0, 3840, 1040];
        let placed = Corner::ALL.map(|corner| corner.place(area, [200, 100], 16));
        assert_eq!(placed, [[1936, 16], [3624, 16], [1936, 924], [3624, 924]]);
    }

    #[test]
    fn measures_the_pc_only_if_it_is_shown() {
        let mut form = Form {
            on: true,
            stats: vec![Stat::Ping, Stat::Clock],
            ..Form::default()
        };
        assert!(!form.needs_usage());
        form.toggle(Stat::Memory);
        assert!(form.needs_usage());
        form.on = false;
        assert!(!form.needs_usage());
    }
}
