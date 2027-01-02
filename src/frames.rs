//! Pictures per second and stutter, from the moments in which a game hands a picture to Windows.

use std::{collections::VecDeque, time::Instant};

use serde::{Deserialize, Serialize};

use crate::{error::Result, sys};

/// Time in units of 100 ns, as Windows counts it.
const SECOND: u64 = 10_000_000;

/// The moment of one picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    pub at: u64,
    /// Told by the graphics part of the kernel. Games with Vulkan or OpenGL are only seen there.
    /// Those with DirectX are seen in both places and must not count twice.
    pub from_kernel: bool,
}

/// Whether Windows lets this user see pictures of games.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Allowed,
    /// The permission counts from the next sign-in.
    AfterSignIn,
    Denied,
    /// Not on this system.
    Impossible,
}

impl Access {
    pub fn now() -> Self {
        if fake().is_some() {
            return Self::Allowed;
        }
        #[cfg(windows)]
        if sys::may_watch_frames() {
            Self::Allowed
        } else if crate::tune::applied(crate::tune::Area::Frames)
            .is_ok_and(|changes| !changes.is_empty())
        {
            Self::AfterSignIn
        } else {
            Self::Denied
        }
        #[cfg(not(windows))]
        Self::Impossible
    }
}

/// Made-up pictures per second, for tests of the window without Windows.
fn fake() -> Option<f64> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("FAKE_FPS").ok()?.parse().ok()
}

/// Where pictures come from.
pub struct Watch {
    real: Option<sys::FrameWatch>,
    begun: Instant,
    sent: u64,
}

impl Watch {
    pub fn start() -> Result<Self> {
        Ok(Self {
            real: match fake() {
                Some(_) => None,
                None => Some(sys::FrameWatch::start()?),
            },
            begun: Instant::now(),
            sent: 0,
        })
    }

    pub fn follow(&self, programs: &[u32]) {
        if let Some(real) = &self.real {
            real.follow(programs);
        }
    }

    /// True when Windows or another program has ended it. Then it has to be started again.
    pub fn has_ended(&self) -> bool {
        self.real.as_ref().is_some_and(sys::FrameWatch::has_ended)
    }

    pub fn take(&mut self) -> Vec<Picture> {
        if let Some(real) = &self.real {
            return real.take();
        }
        let length = (SECOND as f64 / fake().unwrap_or(60.0)) as u64;
        let now = (self.begun.elapsed().as_nanos() / 100) as u64;
        let mut pictures = Vec::new();
        while self.sent + length <= now {
            // One jerk about every five seconds.
            let jerk = self.sent / (5 * SECOND) != (self.sent + length) / (5 * SECOND);
            self.sent += if jerk { length * 12 } else { length };
            pictures.push(Picture {
                at: self.sent,
                from_kernel: false,
            });
        }
        pictures
    }
}

/// What a stretch of play was like for the eye.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Smoothness {
    /// Average pictures per second.
    pub average: f64,
    /// In the slowest hundredth of the pictures.
    pub low: f64,
    pub stutters: usize,
}

/// Follows one game.
#[derive(Default)]
pub struct Frames {
    /// Moments of the last second.
    second: VecDeque<u64>,
    /// Lengths of the last pictures, to know what is normal now.
    usual: VecDeque<u64>,
    /// How many pictures took how many tenths of a millisecond.
    lengths: Vec<u32>,
    last: Option<u64>,
    last_kernel: Option<u64>,
    last_stutter: Option<u64>,
    sees_directx: bool,
    stutters: usize,
}

impl Frames {
    /// Longer than this is a loading screen or a minimised game.
    const LONGEST: u64 = 2 * SECOND;
    const SLOT: u64 = 1000;

    pub fn push(&mut self, picture: Picture) {
        if picture.from_kernel {
            if self.sees_directx {
                return;
            }
            self.last_kernel = Some(picture.at);
        } else if !self.sees_directx {
            self.sees_directx = true;
            // What was counted until now came from the other place.
            if self.last_kernel.is_some() {
                *self = Self {
                    sees_directx: true,
                    ..Self::default()
                };
            }
        }
        let Some(last) = self.last.replace(picture.at) else {
            self.second.push_back(picture.at);
            return;
        };
        if picture.at <= last {
            return;
        }
        let length = picture.at - last;
        if length > Self::LONGEST {
            self.second.clear();
            self.usual.clear();
            self.second.push_back(picture.at);
            return;
        }
        self.look_for_stutter(picture.at, length);
        self.count(length);
        self.second.push_back(picture.at);
        while self
            .second
            .front()
            .is_some_and(|&at| picture.at.saturating_sub(at) > SECOND)
        {
            self.second.pop_front();
        }
    }

    fn count(&mut self, length: u64) {
        let slot = (length / Self::SLOT) as usize;
        if self.lengths.len() <= slot {
            self.lengths.resize(slot + 1, 0);
        }
        self.lengths[slot] += 1;
    }

    /// A picture that takes much longer than the ones before it is seen as a jerk.
    fn look_for_stutter(&mut self, at: u64, length: u64) {
        const COMPARED: usize = 30;
        const TIMES_LONGER: u64 = 3;
        /// Shorter ones are hard to see, however fast the game usually is.
        const VISIBLE: u64 = SECOND / 30;
        /// What follows within this time is felt as one.
        const ONE: u64 = SECOND;
        if self.usual.len() == COMPARED {
            let mut sorted: Vec<u64> = self.usual.iter().copied().collect();
            sorted.sort_unstable();
            let normal = sorted[COMPARED / 2];
            let is_new = self.last_stutter.is_none_or(|last| at - last > ONE);
            if length > normal * TIMES_LONGER && length > VISIBLE {
                if is_new {
                    self.stutters += 1;
                }
                self.last_stutter = Some(at);
            }
            self.usual.pop_front();
        }
        self.usual.push_back(length);
    }

    /// In the last second before the newest picture.
    pub fn per_second(&self) -> Option<f64> {
        let (first, last) = (self.second.front()?, self.second.back()?);
        let time = last.saturating_sub(*first);
        (time > 0).then(|| (self.second.len() - 1) as f64 * SECOND as f64 / time as f64)
    }

    pub fn stutters(&self) -> usize {
        self.stutters
    }

    /// Of the whole time. `None` until there is enough to judge.
    pub fn smoothness(&self) -> Option<Smoothness> {
        const ENOUGH: u32 = 600;
        let count: u32 = self.lengths.iter().sum();
        if count < ENOUGH {
            return None;
        }
        let seconds = |slot: usize| (slot as f64 + 0.5) * Self::SLOT as f64 / SECOND as f64;
        let time: f64 = self
            .lengths
            .iter()
            .enumerate()
            .map(|(slot, count)| seconds(slot) * f64::from(*count))
            .sum();
        let mut slowest = count.div_ceil(100);
        let slot = self
            .lengths
            .iter()
            .rposition(|pictures| {
                slowest = slowest.saturating_sub(*pictures);
                slowest == 0
            })
            .unwrap_or_default();
        Some(Smoothness {
            average: f64::from(count) / time,
            low: 1.0 / seconds(slot),
            stutters: self.stutters,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn play(frames: &mut Frames, from: u64, count: u64, length: u64, from_kernel: bool) -> u64 {
        for number in 1..=count {
            frames.push(Picture {
                at: from + number * length,
                from_kernel,
            });
        }
        from + count * length
    }

    #[test]
    fn counts_pictures_per_second() {
        let mut frames = Frames::default();
        assert_eq!(frames.per_second(), None);
        play(&mut frames, 0, 1000, SECOND / 100, false);
        assert!((frames.per_second().unwrap() - 100.0).abs() < 0.5);
        let all = frames.smoothness().unwrap();
        assert!((all.average - 100.0).abs() < 1.0, "{all:?}");
        assert_eq!(all.stutters, 0);
    }

    #[test]
    fn a_long_picture_is_one_stutter_and_lowers_the_low() {
        let mut frames = Frames::default();
        let mut now = play(&mut frames, 0, 500, SECOND / 100, false);
        // Two jerks right after each other are felt as one.
        for _ in 0..2 {
            now += SECOND / 10;
            frames.push(Picture {
                at: now,
                from_kernel: false,
            });
        }
        now = play(&mut frames, now, 300, SECOND / 100, false);
        now += SECOND / 10;
        frames.push(Picture {
            at: now,
            from_kernel: false,
        });
        play(&mut frames, now, 200, SECOND / 100, false);
        assert_eq!(frames.stutters(), 2);
        // Three of a thousand are slow, so the slowest hundredth is still fast.
        assert!(frames.smoothness().unwrap().low > 90.0);
    }

    #[test]
    fn a_loading_screen_is_no_stutter() {
        let mut frames = Frames::default();
        let now = play(&mut frames, 0, 100, SECOND / 60, false);
        play(&mut frames, now + 30 * SECOND, 100, SECOND / 60, false);
        assert_eq!(frames.stutters(), 0);
        assert!((frames.per_second().unwrap() - 60.0).abs() < 0.5);
    }

    #[test]
    fn a_slower_scene_is_no_stutter() {
        let mut frames = Frames::default();
        let now = play(&mut frames, 0, 300, SECOND / 100, false);
        play(&mut frames, now, 300, SECOND / 50, false);
        assert_eq!(frames.stutters(), 0);
    }

    #[test]
    fn directx_games_do_not_count_twice() {
        let mut frames = Frames::default();
        for number in 1..=700 {
            let at = number * SECOND / 100;
            for from_kernel in [true, false] {
                frames.push(Picture {
                    at: at + u64::from(from_kernel),
                    from_kernel,
                });
            }
        }
        assert!((frames.per_second().unwrap() - 100.0).abs() < 0.5);
        let mut vulkan = Frames::default();
        play(&mut vulkan, 0, 700, SECOND / 80, true);
        assert!((vulkan.per_second().unwrap() - 80.0).abs() < 0.5);
    }
}
