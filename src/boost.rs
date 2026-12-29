//! Game mode: keeps Wi-Fi quiet for as long as the game runs.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crate::{profile::Profile, sys};

/// Also how soon the setting returns after Wi-Fi reconnected, because Windows drops it then.
const CHECK_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Status {
    #[default]
    WaitingForGame,
    /// Wi-Fi scans are paused.
    Active,
    /// The game runs, but no Wi-Fi is connected, so there is nothing to pause.
    NoWifi,
    Failed(String),
}

/// Dropping it puts Wi-Fi back to normal.
pub struct GameMode {
    status: Arc<Mutex<Status>>,
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl GameMode {
    pub fn start(profile: Profile) -> Self {
        let status = Arc::new(Mutex::new(Status::default()));
        let (stop, stopped) = mpsc::channel();
        let worker = thread::spawn({
            let status = status.clone();
            move || {
                let mut quiet = None;
                loop {
                    let next = check(&profile, &mut quiet);
                    *status.lock().unwrap_or_else(PoisonError::into_inner) = next;
                    if stopped.recv_timeout(CHECK_EVERY) != Err(RecvTimeoutError::Timeout) {
                        return;
                    }
                }
            }
        });
        Self {
            status,
            stop: Some(stop),
            worker: Some(worker),
        }
    }

    pub fn status(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for GameMode {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(worker) = self.worker.take() {
            // A worker that panicked has already dropped its hold on Wi-Fi.
            let _ = worker.join();
        }
    }
}

fn check(profile: &Profile, quiet: &mut Option<sys::QuietWifi>) -> Status {
    match sys::find_processes(&profile.processes) {
        Ok(found) if found.is_empty() => {
            *quiet = None;
            return Status::WaitingForGame;
        }
        Ok(_) => {}
        Err(error) => return Status::Failed(error.to_string()),
    }
    if quiet.is_none() {
        match sys::QuietWifi::open() {
            Ok(opened) => *quiet = opened,
            Err(error) => return Status::Failed(error.to_string()),
        }
    }
    match quiet.as_mut().map(sys::QuietWifi::refresh) {
        Some(Ok(true)) => Status::Active,
        Some(Ok(false)) | None => Status::NoWifi,
        Some(Err(error)) => {
            // Opened again on the next check, in case the Wi-Fi service was restarted.
            *quiet = None;
            Status::Failed(error.to_string())
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_game_and_stops_at_once() {
        let profile = Profile::ad_hoc("x", vec!["netlane-no-such-game.exe".into()]).unwrap();
        let started = std::time::Instant::now();
        let mode = GameMode::start(profile);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(mode.status(), Status::WaitingForGame);
        drop(mode);
        assert!(started.elapsed() < CHECK_EVERY);
    }
}
