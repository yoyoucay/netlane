//! Records a game for some seconds without sending anything, to see whether streaming works.

use std::{
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use super::{Job, Setup, Trouble, flv, publisher::Packet};
use crate::{error::Result, sys};

#[derive(Debug, Clone, Default)]
pub struct Trial {
    pub setup: Setup,
    pub seconds: f64,
    pub pictures: usize,
    pub key_pictures: usize,
    pub video_kbit: f64,
    pub sounds: usize,
    /// The longest time between two pictures.
    pub longest_gap_ms: u32,
    pub problem: Option<Trouble>,
}

pub fn run(job: &Job, time: Duration) -> Result<Trial> {
    let packets = Arc::<Mutex<Vec<Packet>>>::default();
    // The recorder stops at the end of this block, and then nothing is added any more.
    let (setup, problem, seconds) = {
        let recorder = sys::Recorder::start(job, {
            let packets = Arc::clone(&packets);
            Arc::new(move |packet| {
                packets
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(packet);
            })
        })?;
        let begin = Instant::now();
        while begin.elapsed() < time && recorder.problem().is_none() {
            thread::sleep(Duration::from_millis(100));
        }
        let seconds = begin.elapsed().as_secs_f64();
        (recorder.setup().clone(), recorder.problem(), seconds)
    };
    let mut packets = std::mem::take(&mut *packets.lock().unwrap_or_else(PoisonError::into_inner));
    packets.sort_by_key(Packet::time);
    let mut trial = Trial {
        setup,
        problem,
        ..summary(&packets, seconds)
    };
    trial.seconds = seconds;
    Ok(trial)
}

fn summary(packets: &[Packet], seconds: f64) -> Trial {
    let mut trial = Trial::default();
    let (mut bytes, mut last) = (0, None);
    for packet in packets {
        match packet {
            Packet::Picture { time, data, .. } => {
                trial.pictures += 1;
                trial.key_pictures += usize::from(flv::is_key_picture(data));
                bytes += data.len();
                let gap = time.saturating_sub(last.replace(*time).unwrap_or(*time));
                trial.longest_gap_ms = trial.longest_gap_ms.max(gap);
            }
            Packet::Sound { .. } => trial.sounds += 1,
        }
    }
    trial.video_kbit = bytes as f64 * 8.0 / 1000.0 / seconds.max(0.1);
    trial
}

impl Trial {
    /// For whoever helps the player.
    pub fn technical(&self) -> String {
        format!(
            "{}: {} pictures in {:.1} s, {} key pictures, longest gap {} ms, {:.0} kbit/s, {} sound blocks",
            self.setup.encoder,
            self.pictures,
            self.seconds,
            self.key_pictures,
            self.longest_gap_ms,
            self.video_kbit,
            self.sounds
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_what_came() {
        let picture = |time, kind| Packet::Picture {
            time,
            shift: 0,
            data: vec![0, 0, 1, 0x67, 1, 2, 3, 0, 0, 1, 0x68, 4, 0, 0, 1, kind, 9],
        };
        let sound = Packet::Sound {
            time: 20,
            data: vec![1, 2],
        };
        let packets = [picture(0, 0x65), sound, picture(50, 0x41)];
        let trial = summary(&packets, 1.0);
        assert_eq!(
            (trial.pictures, trial.key_pictures, trial.sounds),
            (2, 1, 1)
        );
        assert_eq!(trial.longest_gap_ms, 50);
    }
}
