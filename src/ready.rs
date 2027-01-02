//! Looks at the PC and the connection before a game, and says what to put right first.

use std::{thread, time::Duration};

use chrono::{Local, NaiveDate};

use crate::{
    analysis::{Segment, ms},
    apps::{Memory, size},
    gpu::{Heat, Reading},
    i18n::tr,
    report::Connection,
    sys,
    tips::{self, Step, Tip},
    verdict::Quality,
};

/// Bytes since the connection was set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub free: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Driver {
    /// Of the card, as the driver calls it.
    pub card: String,
    pub date: NaiveDate,
}

/// What was found. `None` where the system does not tell, or where it does not apply.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pc {
    /// Mbit/s down and up.
    pub traffic: Option<[f64; 2]>,
    pub memory: Option<Memory>,
    pub space: Option<Space>,
    /// Strength in percent. `None` with a cable.
    pub wifi: Option<u8>,
    pub drivers: Vec<Driver>,
    /// `None` without a battery.
    pub on_battery: Option<bool>,
}

impl Pc {
    /// Takes two seconds, to see what is being downloaded.
    pub fn read() -> Self {
        const WATCH: Duration = Duration::from_secs(2);
        let before = sys::traffic();
        thread::sleep(WATCH);
        let traffic = before.zip(sys::traffic()).map(|(before, now)| {
            let speed = |before: u64, now: u64| {
                now.saturating_sub(before) as f64 * 8.0 / 1e6 / WATCH.as_secs_f64()
            };
            [
                speed(before.received, now.received),
                speed(before.sent, now.sent),
            ]
        });
        Self {
            traffic,
            memory: sys::memory().ok(),
            space: sys::free_space(),
            wifi: sys::wifi_signal(),
            drivers: sys::graphics_drivers(),
            on_battery: sys::on_battery(),
        }
    }
}

/// What needs attention comes first.
pub fn check(
    pc: &Pc,
    connection: Option<&Connection<'_>>,
    card: Option<&Reading>,
    today: NaiveDate,
) -> Vec<Tip> {
    let mut tips = Vec::new();
    if let Some(connection) = connection {
        tips.extend(ping(connection));
        tips.push(tips::vpn(connection));
    }
    tips.extend(pc.wifi.map(wifi));
    tips.extend(pc.traffic.map(traffic));
    tips.extend(pc.memory.map(memory));
    tips.extend(pc.space.map(space));
    tips.extend(pc.on_battery.map(battery));
    tips.extend(card.and_then(heat));
    tips.extend(driver(&pc.drivers, card, today));
    tips.sort_by_key(|tip| tip.fine);
    tips
}

fn ping(connection: &Connection<'_>) -> Option<Tip> {
    let summary = connection.analyzer.summary(Segment::Remote)?;
    if summary.median.is_nan() {
        return Some(Tip::todo(
            tr("Your connection doesn't answer. Restart your router, then check again."),
            Some(Step::Test),
        ));
    }
    let ping = ms(summary.median);
    Some(match Quality::of(summary.median) {
        Quality::Good => Tip::fine(tr!("Your ping is good: {ping}", ping = ping)),
        Quality::Slow | Quality::Bad => Tip::todo(
            tr!(
                "Your ping is high: {ping}. A test shows where it comes from.",
                ping = ping
            ),
            Some(Step::Test),
        ),
    })
}

fn wifi(percent: u8) -> Tip {
    const WEAK: u8 = 60;
    if percent < WEAK {
        Tip::todo(
            tr!(
                "Your Wi-Fi signal is weak: {percent}%. Move closer to your router or use a cable.",
                percent = percent
            ),
            None,
        )
    } else {
        Tip::fine(tr!(
            "Your Wi-Fi signal is good: {percent}%",
            percent = percent
        ))
    }
}

fn traffic([down, up]: [f64; 2]) -> Tip {
    /// Enough to fill a slow line. Chats and the web need less.
    const MUCH_DOWN: f64 = 8.0;
    const MUCH_UP: f64 = 2.0;
    let speed = |mbit: f64| format!("{mbit:.0}");
    if up >= MUCH_UP {
        let text = tr!(
            "This PC is uploading at {speed} Mbit/s, which causes lag. Pause it while you play.",
            speed = speed(up)
        );
        Tip::todo(text, None)
    } else if down >= MUCH_DOWN {
        let text = tr!(
            "This PC is downloading at {speed} Mbit/s, which can cause lag. Pause it while you play.",
            speed = speed(down)
        );
        Tip::todo(text, None)
    } else {
        Tip::fine(tr("No large downloads or uploads on this PC"))
    }
}

fn memory(memory: Memory) -> Tip {
    const ALMOST_FULL: f64 = 85.0;
    if memory.percent() >= ALMOST_FULL {
        let text = tr!(
            "Your memory is {percent}% full. Close programs you don't need.",
            percent = format!("{:.0}", memory.percent())
        );
        Tip::todo(text, Some(Step::Programs))
    } else {
        Tip::fine(tr!(
            "Enough free memory: {size}",
            size = size(memory.total.saturating_sub(memory.used))
        ))
    }
}

fn space(space: Space) -> Tip {
    const LITTLE: u64 = 15 << 30;
    let free = size(space.free);
    if space.free < LITTLE {
        let text = tr!(
            "Only {size} free on your system drive. Free up space, or games can stutter and updates fail.",
            size = free
        );
        Tip::todo(text, None)
    } else {
        Tip::fine(tr!("Enough free disk space: {size}", size = free))
    }
}

fn battery(on_battery: bool) -> Tip {
    if on_battery {
        Tip::todo(
            tr("Your PC runs on battery, which slows games down. Plug it in."),
            None,
        )
    } else {
        Tip::fine(tr("Your PC is plugged in"))
    }
}

fn heat(card: &Reading) -> Option<Tip> {
    let degrees = format!("{:.0}", card.hottest()?);
    Some(if card.heat()? == Heat::Hot {
        let text = tr!(
            "Your graphics card is already hot: {degrees} °C. Close programs that use it.",
            degrees = degrees
        );
        Tip::todo(text, Some(Step::Programs))
    } else {
        Tip::fine(tr!(
            "Your graphics card isn't too hot: {degrees} °C",
            degrees = degrees
        ))
    })
}

fn driver(drivers: &[Driver], card: Option<&Reading>, today: NaiveDate) -> Option<Tip> {
    const OLD_DAYS: i64 = 365;
    // Laptops have two cards. Games run on the one that netlane reads.
    let driver = card
        .and_then(|card| drivers.iter().find(|driver| driver.card == card.name))
        .or_else(|| drivers.iter().max_by_key(|driver| driver.date))?;
    let month = driver.date.format("%m/%Y").to_string();
    Some(if (today - driver.date).num_days() > OLD_DAYS {
        let text = tr!(
            "Your graphics driver is from {month}. Install the newest one from the maker of {card}.",
            month = month,
            card = driver.card
        );
        Tip::todo(text, None)
    } else {
        Tip::fine(tr!("Your graphics driver is from {month}", month = month))
    })
}

/// Today, for `check`.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn day(year: i32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, 3, 14).unwrap()
    }

    fn good() -> Pc {
        Pc {
            traffic: Some([0.4, 0.1]),
            memory: Some(Memory {
                used: 8 << 30,
                total: 32 << 30,
            }),
            space: Some(Space {
                free: 200 << 30,
                total: 900 << 30,
            }),
            wifi: Some(90),
            drivers: vec![Driver {
                card: "Radeon".into(),
                date: day(2027),
            }],
            on_battery: Some(false),
        }
    }

    #[test]
    fn a_good_pc_has_nothing_to_do() {
        let tips = check(&good(), None, None, day(2027));
        assert_eq!(tips.len(), 6);
        assert!(tips.iter().all(|tip| tip.fine), "{tips:?}");
        assert!(check(&Pc::default(), None, None, day(2027)).is_empty());
    }

    #[test]
    fn every_problem_is_named_and_comes_first() {
        let pc = Pc {
            traffic: Some([90.0, 0.0]),
            memory: Some(Memory {
                used: 31 << 30,
                total: 32 << 30,
            }),
            space: Some(Space {
                free: 3 << 30,
                total: 900 << 30,
            }),
            wifi: Some(30),
            on_battery: Some(true),
            ..good()
        };
        let tips = check(&pc, None, None, day(2029));
        assert!(tips.iter().all(|tip| !tip.fine), "{tips:?}");
        let text: String = tips.iter().map(|tip| tip.text.as_str()).collect();
        for part in ["30%", "90 Mbit/s", "97%", "3.0 GB", "battery", "03/2027"] {
            assert!(text.contains(part), "{part} is missing in {text}");
        }
        let one = Pc {
            on_battery: Some(true),
            ..good()
        };
        assert!(!check(&one, None, None, day(2027))[0].fine);
    }

    #[test]
    fn reads_this_pc() {
        let pc = Pc::read();
        assert!(pc.memory.is_some());
        assert!(pc.space.is_some_and(|space| space.free <= space.total));
    }
}
