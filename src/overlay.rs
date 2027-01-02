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
    Fps,
    Stutter,
    CardTemperature,
    CardUse,
    Processor,
    Memory,
    Played,
    Clock,
}

impl Stat {
    /// In the order in which they are shown.
    pub const ALL: [Self; 10] = [
        Self::Ping,
        Self::Lag,
        Self::Fps,
        Self::Stutter,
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
            Self::Fps => tr("FPS"),
            Self::Stutter => tr("Stutters since the start"),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// One value below the other.
    List,
    /// All values beside each other.
    Line,
}

impl Direction {
    pub const ALL: [Self; 2] = [Self::List, Self::Line];

    pub fn name(self) -> &'static str {
        match self {
            Self::List => tr("List"),
            Self::Line => tr("One line"),
        }
    }
}

/// Red, green and blue.
pub type Rgb = [u8; 3];

/// The file in `assets` that the window of netlane uses too.
pub const FONT: &[u8] = include_bytes!("../assets/PlusJakartaSans-SemiBold.ttf");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    /// Off until the player wants it: nobody can test it with every anti-cheat system.
    pub on: bool,
    pub stats: Vec<Stat>,
    pub when: When,
    pub corner: Corner,
    pub size: Size,
    pub direction: Direction,
    pub background: Rgb,
    /// Of the background, in percent. The text always stays solid.
    pub opacity: u8,
    pub text: Rgb,
    /// Green, yellow and red for values that are good, slow or bad.
    pub status_colors: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            on: false,
            stats: vec![Stat::Ping, Stat::Lag, Stat::CardTemperature, Stat::CardUse],
            when: When::GameOpen,
            corner: Corner::TopLeft,
            size: Size::Medium,
            direction: Direction::List,
            background: [0x12, 0x21, 0x2a],
            opacity: 85,
            text: [0xe6, 0xee, 0xf0],
            status_colors: true,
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

    /// Puts colours, size and place back, and keeps what is shown and when.
    pub fn reset_look(&mut self) {
        *self = Self {
            on: self.on,
            stats: std::mem::take(&mut self.stats),
            when: self.when,
            ..Self::default()
        };
    }

    /// Whether the text stands out from the background. With little background, its shadow helps.
    pub fn is_readable(&self) -> bool {
        const ENOUGH: f64 = 3.0;
        self.opacity < 40 || contrast(self.text, self.background) >= ENOUGH
    }

    pub fn ink(&self, tone: Tone) -> Rgb {
        match tone {
            Tone::Good if self.status_colors => [0x5f, 0xc4, 0x8f],
            Tone::Slow if self.status_colors => [0xf0, 0xcf, 0x5a],
            Tone::Bad if self.status_colors => [0xff, 0x7a, 0x66],
            _ => self.text,
        }
    }

    /// Names are quieter than their values.
    pub fn label_ink(&self) -> Rgb {
        const QUIETER: f32 = 0.28;
        let mix = |i: usize| {
            let (text, ground) = (f32::from(self.text[i]), f32::from(self.background[i]));
            (text + (ground - text) * QUIETER) as u8
        };
        [mix(0), mix(1), mix(2)]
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
    pub fps: Option<f64>,
    pub stutters: Option<usize>,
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
        // What is smooth depends on the game and the screen, so there is no color.
        Stat::Fps => Line {
            label: tr("FPS"),
            value: values
                .fps
                .map_or_else(|| "-".into(), |fps| format!("{fps:.0}")),
            tone: Tone::Plain,
        },
        Stat::Stutter => Line {
            label: tr("Stutters"),
            value: values
                .stutters
                .map_or_else(|| "-".into(), |count| count.to_string()),
            tone: Tone::Plain,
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

/// As in the guidelines for accessible pages: 1 is no difference, 21 is black on white.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |color: Rgb| {
        let part = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(color[0]) + 0.7152 * part(color[1]) + 0.0722 * part(color[2])
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A text and where it stands, in pixels from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub ink: Rgb,
    pub x: i32,
    pub y: i32,
    pub width: i32,
}

/// Where every text goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub size: [i32; 2],
    pub text_height: i32,
    pub radius: i32,
    pub runs: Vec<Run>,
}

impl Layout {
    /// Where the letters of a run stand. Capital letters of `FONT` are 0.745 of its size high, so
    /// this puts them in the middle.
    pub fn baseline(&self, run: &Run) -> i32 {
        run.y + self.text_height * 87 / 100
    }
}

/// `scale` is how finely the screen shows things, in percent. `width` measures a text.
pub fn arrange(
    form: &Form,
    lines: &[Line],
    scale: i32,
    mut width: impl FnMut(&str) -> i32,
) -> Layout {
    let text_height = form.size.text_height() * scale / 100;
    let (row, padding) = (text_height * 3 / 2, text_height * 2 / 3);
    let mut runs = Vec::with_capacity(lines.len() * 2);
    let mut add = |text: &str, ink, x, y, width| {
        runs.push(Run {
            text: text.into(),
            ink,
            x,
            y,
            width,
        });
    };
    let measured: Vec<(i32, i32)> = lines
        .iter()
        .map(|line| (width(line.label), width(&line.value)))
        .collect();
    let size = match form.direction {
        Direction::List => {
            let labels = measured.iter().map(|m| m.0).max().unwrap_or(0);
            let values = measured.iter().map(|m| m.1).max().unwrap_or(0);
            // In steps, so that the window does not change its width with every digit.
            let step = text_height * 2;
            let inside = (labels + text_height + values + step - 1) / step * step;
            let mut y = padding;
            for (line, (label, value)) in lines.iter().zip(&measured) {
                add(line.label, form.label_ink(), padding, y, *label);
                let x = padding + inside - value;
                add(&line.value, form.ink(line.tone), x, y, *value);
                y += row;
            }
            // The last row has no space below its text.
            [inside + 2 * padding, y - (row - text_height) + padding]
        }
        Direction::Line => {
            let (near, far) = (text_height / 2, text_height * 5 / 4);
            let height = text_height + text_height / 4 + padding;
            let y = (height - text_height) / 2;
            let mut x = padding;
            for (line, (label, value)) in lines.iter().zip(&measured) {
                add(line.label, form.label_ink(), x, y, *label);
                x += label + near;
                add(&line.value, form.ink(line.tone), x, y, *value);
                // A little room, so that the others do not move with every digit.
                x += (*value).max(text_height * 2) + far;
            }
            [x - far + padding, height]
        }
    };
    Layout {
        size,
        text_height,
        radius: padding,
        runs,
    }
}

/// The picture of the window: blue, green, red and opacity for each pixel, with the colours
/// already multiplied by the opacity, as Windows wants it. `coverage` says how much of each pixel
/// the texts cover.
pub fn compose(form: &Form, layout: &Layout, coverage: &[u8]) -> Vec<u8> {
    const SHADOW: f32 = 0.75;
    let [width, height] = layout.size;
    let (columns, rows) = (width.max(0) as usize, height.max(0) as usize);
    if coverage.len() < columns * rows {
        return Vec::new();
    }
    let mut inks = vec![form.text; columns * rows];
    for run in &layout.runs {
        // Letters can reach a little over the sides.
        let (left, right) = (
            (run.x - 1).clamp(0, width),
            (run.x + run.width + 2).clamp(0, width),
        );
        let bottom = (run.y + layout.text_height * 3 / 2).clamp(0, height);
        for y in run.y.clamp(0, height)..bottom {
            let start = y as usize * columns;
            inks[start + left as usize..start + right as usize].fill(run.ink);
        }
    }
    let ground = f32::from(form.opacity.min(100)) / 100.0;
    let covered = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= width || y >= height {
            0.0
        } else {
            f32::from(coverage[y as usize * columns + x as usize]) / 255.0
        }
    };
    let mut pixels = Vec::with_capacity(columns * rows * 4);
    for y in 0..height {
        for x in 0..width {
            // From the bottom to the top: background, shadow of the text, text.
            let mut alpha = ground * inside(layout, x, y);
            let mut color = form.background.map(|c| f32::from(c) * alpha);
            let text = covered(x, y);
            let around = [(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1)]
                .into_iter()
                .map(|(dx, dy)| covered(x + dx, y + dy))
                .fold(text, f32::max);
            // Only as much as the background leaves open, or dark text would get a dark edge.
            let shadow = around * SHADOW * (1.0 - ground);
            let edge = shadow_color(form.text);
            let ink = inks[y as usize * columns + x as usize];
            for (layer, part) in [(edge, shadow), (ink, text)] {
                for (channel, value) in color.iter_mut().zip(layer) {
                    *channel = *channel * (1.0 - part) + f32::from(value) * part;
                }
                alpha = alpha * (1.0 - part) + part;
            }
            let [red, green, blue] = color.map(|c| c.round().clamp(0.0, 255.0) as u8);
            pixels.extend([blue, green, red, (alpha * 255.0).round() as u8]);
        }
    }
    pixels
}

/// Dark behind bright text, and the other way round.
fn shadow_color(text: Rgb) -> Rgb {
    let black = [0; 3];
    if contrast(text, black) >= contrast(text, [255; 3]) {
        black
    } else {
        [255; 3]
    }
}

/// How much of a pixel lies inside the round corners.
fn inside(layout: &Layout, x: i32, y: i32) -> f32 {
    let radius = layout.radius as f32;
    let from_corner = |at: i32, length: i32| {
        let (at, length) = (at as f32 + 0.5, length as f32);
        (radius - at).max(at - (length - radius)).max(0.0)
    };
    let (dx, dy) = (
        from_corner(x, layout.size[0]),
        from_corner(y, layout.size[1]),
    );
    (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
}

/// Everything the window needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub lines: Vec<Line>,
    pub form: Form,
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
            fps: Some(91.6),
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
        assert_eq!((shown[2].label, shown[2].value.as_str()), ("FPS", "92"));
        assert_eq!(shown[3].value, "-");
        assert_eq!(
            (shown[7].value.as_str(), shown[7].tone),
            ("93%", Tone::Slow)
        );
        assert_eq!(shown[8].value, "1 h 12 min");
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

    fn two_lines() -> Vec<Line> {
        [
            ("Ping", "16 ms", Tone::Good),
            ("Time", "21:05", Tone::Plain),
        ]
        .map(|(label, value, tone)| Line {
            label,
            value: value.into(),
            tone,
        })
        .into()
    }

    /// Every letter is ten pixels wide.
    fn arranged(form: &Form) -> Layout {
        arrange(form, &two_lines(), 100, |text| {
            text.chars().count() as i32 * 10
        })
    }

    #[test]
    fn every_text_fits_into_the_window() {
        for direction in Direction::ALL {
            for size in Size::ALL {
                let form = Form {
                    direction,
                    size,
                    ..Form::default()
                };
                let layout = arranged(&form);
                let [width, height] = layout.size;
                for run in &layout.runs {
                    assert!(run.x > 0 && run.x + run.width < width, "{layout:?}");
                    assert!(
                        run.y > 0 && run.y + layout.text_height < height,
                        "{layout:?}"
                    );
                }
                assert_eq!(layout.runs.len(), 4);
            }
        }
        let list = arranged(&Form::default()).size;
        let line = arranged(&Form {
            direction: Direction::Line,
            ..Form::default()
        })
        .size;
        assert!(line[0] > list[0] && line[1] < list[1]);
    }

    #[test]
    fn only_the_background_becomes_transparent() {
        let form = Form {
            opacity: 0,
            background: [10, 20, 30],
            ..Form::default()
        };
        let layout = arranged(&form);
        let (width, height) = (layout.size[0] as usize, layout.size[1] as usize);
        let value = &layout.runs[1];
        let at = (value.y as usize + 3) * width + value.x as usize + 3;
        let mut coverage = vec![0; width * height];
        coverage[at] = 255;
        let pixel = |pixels: &[u8], at: usize| <[u8; 4]>::try_from(&pixels[at * 4..][..4]).unwrap();
        let clear = compose(&form, &layout, &coverage);
        assert_eq!(
            pixel(&clear, at),
            [0x8f, 0xc4, 0x5f, 255],
            "green text, solid"
        );
        assert_eq!(pixel(&clear, at + 20), [0; 4], "nothing behind it");
        assert_eq!(
            pixel(&clear, at + 1)[..3],
            [0; 3],
            "a black shadow beside it"
        );
        assert!(pixel(&clear, at + 1)[3] > 150);

        let solid = Form {
            opacity: 100,
            ..form
        };
        let filled = compose(&solid, &layout, &coverage);
        assert_eq!(pixel(&filled, at + 20), [30, 20, 10, 255]);
        assert_eq!(pixel(&filled, at + 1), [30, 20, 10, 255], "needs no shadow");
        assert_eq!(pixel(&filled, 0), [0; 4], "round corner");
        assert!(compose(&solid, &layout, &[]).is_empty());
    }

    #[test]
    fn warns_about_text_that_cannot_be_read() {
        let mut form = Form::default();
        assert!(form.is_readable());
        form.text = [0x20, 0x30, 0x40];
        assert!(!form.is_readable());
        form.opacity = 10;
        assert!(form.is_readable(), "the shadow helps");
        form.corner = Corner::BottomRight;
        form.toggle(Stat::Clock);
        form.on = true;
        form.reset_look();
        assert!(form.on && form.stats.contains(&Stat::Clock));
        assert_eq!((form.corner, form.opacity), (Corner::TopLeft, 85));
    }

    #[test]
    fn status_colors_can_be_switched_off() {
        let mut form = Form::default();
        assert_ne!(form.ink(Tone::Bad), form.text);
        form.status_colors = false;
        assert_eq!(form.ink(Tone::Bad), form.text);
    }
}
