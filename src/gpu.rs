//! Temperature and power of the graphics card.

use std::{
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

type Latest = Arc<Mutex<Option<std::result::Result<Option<Reading>, String>>>>;

/// Reads the card in the background until dropped.
pub struct Monitor {
    latest: Latest,
    _stop: Sender<()>,
}

impl Monitor {
    pub fn start() -> Self {
        let latest = Latest::default();
        let (stop, stopped) = mpsc::channel::<()>();
        thread::spawn({
            let latest = latest.clone();
            move || {
                // Kept open between readings. The driver interface stays on this one thread.
                let mut gpu = None;
                loop {
                    let result = read_with(&mut gpu).map_err(|e| e.to_string());
                    *latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
                    if stopped.recv_timeout(READ_EVERY) != Err(RecvTimeoutError::Timeout) {
                        return;
                    }
                }
            }
        });
        Self {
            latest,
            _stop: stop,
        }
    }

    /// `None` until the first reading.
    pub fn latest(&self) -> Option<std::result::Result<Option<Reading>, String>> {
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
}
