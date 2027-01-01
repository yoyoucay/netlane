use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use chrono::{DateTime, Local};

use crate::{
    analysis::{Spike, Tick, ms},
    error::Error,
    i18n::tr,
    path::NetPath,
    profile::Profile,
    target::Target,
    vpn,
};

const REDISCOVER: Duration = Duration::from_secs(5);

pub enum Source {
    Fixed(Target),
    Game(Box<Profile>),
}

pub enum Event {
    Path(Target, NetPath),
    Tick(DateTime<Local>, Tick),
    Notice(Error),
    /// Probing cannot continue.
    Fatal(Error),
}

type SharedPath = Arc<Mutex<Option<NetPath>>>;

/// Background probing. Dropping it stops the threads.
pub struct Monitor {
    pub events: Receiver<Event>,
    stop: Arc<AtomicBool>,
}

impl Monitor {
    pub fn start(source: Source, interval: Duration) -> Self {
        let (sender, events) = mpsc::channel();
        let path = SharedPath::default();
        let stop = Arc::new(AtomicBool::new(false));
        thread::spawn({
            let (sender, path, stop) = (sender.clone(), path.clone(), stop.clone());
            move || follow_target(&source, &path, &sender, &stop)
        });
        thread::spawn({
            let stop = stop.clone();
            move || probe_loop(&path, interval, &sender, &stop)
        });
        Self { events, stop }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// PoE-style games move to another server on every zone change, so the target is re-checked.
fn follow_target(source: &Source, path: &SharedPath, events: &Sender<Event>, stop: &AtomicBool) {
    // Turning a VPN on or off changes the route to the same server.
    let mut current: Option<(Target, Option<String>)> = None;
    while !stop.load(Ordering::Relaxed) {
        let found = match source {
            Source::Fixed(target) => Ok(target.clone()),
            Source::Game(profile) => Target::from_game(profile),
        };
        let event = match found {
            Ok(target)
                if current.as_ref().is_some_and(|(last, vpn)| {
                    *last == target && *vpn == vpn::on_the_way_to(target.address)
                }) =>
            {
                None
            }
            Ok(target) => match NetPath::trace(target.address) {
                Ok(traced) => {
                    *path.lock().unwrap_or_else(PoisonError::into_inner) = Some(traced.clone());
                    current = Some((target.clone(), traced.vpn.clone()));
                    Some(Event::Path(target, traced))
                }
                Err(error @ Error::IcmpUnavailable(_)) => Some(Event::Fatal(error)),
                Err(error) => Some(Event::Notice(error)),
            },
            Err(error) => Some(Event::Notice(error)),
        };
        if event.is_some_and(|e| events.send(e).is_err()) {
            return;
        }
        thread::sleep(REDISCOVER);
    }
}

fn probe_loop(path: &SharedPath, interval: Duration, events: &Sender<Event>, stop: &AtomicBool) {
    let timeout = Duration::from_millis(1000);
    while !stop.load(Ordering::Relaxed) {
        let next = Instant::now() + interval;
        let snapshot = path.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(snapshot) = snapshot {
            let event = match snapshot.tick(timeout) {
                Ok(tick) => Event::Tick(Local::now(), tick),
                Err(error) => Event::Fatal(error),
            };
            if events.send(event).is_err() {
                return;
            }
        }
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

pub fn spike_size(spike: Spike) -> String {
    match (spike.rtt, spike.baseline) {
        (Some(rtt), Some(base)) => tr!(
            "{ping} instead of {usual}",
            ping = ms(rtt),
            usual = ms(base)
        ),
        (Some(rtt), None) => ms(rtt),
        (None, _) => tr("no answer").into(),
    }
}
