//! Keeps a stream going while the line is sometimes too slow for it.

use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use super::{
    Trouble, flv,
    rtmp::{Address, Connection, Description},
};
use crate::error::Result;

/// From the encoder, with the time in milliseconds since the stream began.
pub enum Packet {
    Picture {
        /// When it is decoded.
        time: u32,
        /// How much later it is shown. Encoders can send pictures out of order to save data.
        shift: u32,
        data: Vec<u8>,
    },
    Sound {
        time: u32,
        data: Vec<u8>,
    },
}

impl Packet {
    pub fn time(&self) -> u32 {
        match self {
            Self::Picture { time, .. } | Self::Sound { time, .. } => *time,
        }
    }
}

/// How the stream goes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Health {
    /// Of the last seconds.
    pub mbit: f64,
    pub sent: u64,
    /// Pictures that were left out, because the line was too slow.
    pub dropped: u64,
}

#[derive(Default)]
struct Queue {
    packets: VecDeque<Packet>,
    /// Everything is left out until the next key picture, because others need those before them.
    skipping: bool,
    health: Health,
    window: VecDeque<(Instant, usize)>,
    over: bool,
    problem: Option<Trouble>,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    filled: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Queue {
    /// Viewers wait longer with every second in here.
    const LONGEST: u32 = 2000;

    fn add(&mut self, packet: Packet) {
        let late = self
            .packets
            .front()
            .is_some_and(|first| packet.time().saturating_sub(first.time()) > Self::LONGEST);
        if late && !self.skipping {
            self.skipping = true;
            let before = self.packets.len();
            self.packets
                .retain(|packet| matches!(packet, Packet::Sound { .. }));
            self.health.dropped += (before - self.packets.len()) as u64;
        }
        if let Packet::Picture { data, .. } = &packet {
            if self.skipping && flv::is_key_picture(data) && !late {
                self.skipping = false;
            }
            if self.skipping {
                self.health.dropped += 1;
                return;
            }
        }
        self.packets.push_back(packet);
    }

    fn sent(&mut self, now: Instant, bytes: usize, was_picture: bool) {
        const SECONDS: Duration = Duration::from_secs(4);
        self.health.sent += u64::from(was_picture);
        self.window.push_back((now, bytes));
        while self
            .window
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) > SECONDS)
        {
            self.window.pop_front();
        }
        let bytes: usize = self.window.iter().map(|(_, bytes)| bytes).sum();
        let time = self.window.front().map_or(0.0, |(at, _)| {
            now.saturating_duration_since(*at).as_secs_f64()
        });
        if time > 1.0 {
            self.health.mbit = bytes as f64 * 8.0 / 1e6 / time;
        }
    }
}

/// A stream that is online. Dropping it ends the stream.
pub struct Publisher {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Publisher {
    /// Returns once the service has accepted the stream.
    pub fn start(address: Address, description: &Description) -> Result<Self> {
        let mut line = Connection::open(&address)?;
        line.describe(description)?;
        let shared = Arc::<Shared>::default();
        let rate = description.audio_rate;
        let thread = thread::spawn({
            let shared = Arc::clone(&shared);
            move || match run(&shared, &mut line, rate) {
                Ok(()) => line.close(&address),
                Err(error) => {
                    let mut queue = shared.lock();
                    queue.problem = Some(error.into());
                    queue.over = true;
                }
            }
        });
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// Never waits. What the line cannot carry is left out.
    pub fn send(&self, packet: Packet) {
        self.shared.lock().add(packet);
        self.shared.filled.notify_one();
    }

    pub fn health(&self) -> Health {
        self.shared.lock().health
    }

    /// Why the stream has ended by itself.
    pub fn problem(&self) -> Option<Trouble> {
        self.shared.lock().problem.clone()
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        self.shared.lock().over = true;
        self.shared.filled.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(shared: &Shared, line: &mut Connection, audio_rate: u32) -> Result<()> {
    const LOOK_EVERY: Duration = Duration::from_millis(500);
    let mut has_video = false;
    let mut has_audio = false;
    let mut last = 0;
    loop {
        line.look_after()?;
        let packet = {
            let mut queue = shared.lock();
            if queue.packets.is_empty() && !queue.over {
                queue = shared
                    .filled
                    .wait_timeout(queue, LOOK_EVERY)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            match queue.packets.pop_front() {
                Some(packet) => packet,
                None if queue.over => return Ok(()),
                None => continue,
            }
        };
        let (length, is_picture) = match packet {
            Packet::Picture { time, shift, data } => {
                // Services do not like it when time runs backwards.
                let shown = time + shift;
                let time = time.max(last);
                last = time;
                if !has_video {
                    // Nobody can show anything before the first key picture.
                    let Some(header) = flv::video_header(&data) else {
                        continue;
                    };
                    line.video(time, &header)?;
                    has_video = true;
                }
                let body = flv::video(&data, shown.saturating_sub(time));
                line.video(time, &body)?;
                (body.len(), true)
            }
            Packet::Sound { time, data } => {
                if !has_audio {
                    let Some(header) = flv::audio_header(audio_rate) else {
                        continue;
                    };
                    line.audio(time, &header)?;
                    has_audio = true;
                }
                let body = flv::audio(&data);
                line.audio(time, &body)?;
                (body.len(), false)
            }
        };
        shared.lock().sent(Instant::now(), length, is_picture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(time: u32, key: bool) -> Packet {
        Packet::Picture {
            time,
            shift: 0,
            data: vec![0, 0, 1, if key { 0x65 } else { 0x41 }, 1],
        }
    }

    #[test]
    fn a_slow_line_leaves_out_pictures_until_a_key_picture() {
        let mut queue = Queue::default();
        queue.add(picture(0, true));
        for time in 1..=20 {
            queue.add(picture(time * 100, false));
        }
        queue.add(Packet::Sound {
            time: 2050,
            data: Vec::new(),
        });
        assert_eq!((queue.packets.len(), queue.health.dropped), (1, 21));
        queue.add(picture(2100, false));
        assert_eq!((queue.packets.len(), queue.health.dropped), (1, 22));
        queue.add(picture(2200, true));
        queue.add(picture(2300, false));
        assert_eq!((queue.packets.len(), queue.health.dropped), (3, 22));
    }
}
