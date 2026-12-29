use std::{
    io::{self, Read},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use ureq::{Agent, SendBody};

use crate::error::{Error, Result};

const STREAMS: usize = 4;
const TRANSFER_BYTES: u64 = 25_000_000;
const RETRY_DELAY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Download,
    Upload,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    bytes: AtomicU64,
    last_error: Mutex<Option<String>>,
}

/// Saturates the line in one direction until finished or dropped.
pub struct Load {
    shared: Arc<Shared>,
    started: Instant,
    url: String,
    workers: Vec<JoinHandle<()>>,
}

pub struct Transferred {
    pub mbit_per_s: f64,
    pub megabytes: f64,
}

impl Load {
    pub fn start(base_url: &str, direction: Direction) -> Self {
        let shared = Arc::new(Shared::default());
        let base = base_url.trim_end_matches('/');
        let url = match direction {
            Direction::Download => format!("{base}/__down?bytes={TRANSFER_BYTES}"),
            Direction::Upload => format!("{base}/__up"),
        };
        let agent: Agent = Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();
        let workers = (0..STREAMS)
            .map(|_| {
                let (shared, url, agent) = (shared.clone(), url.clone(), agent.clone());
                thread::spawn(move || run(&agent, &url, direction, &shared))
            })
            .collect();
        Self {
            shared,
            started: Instant::now(),
            url,
            workers,
        }
    }

    pub fn finish(mut self) -> Result<Transferred> {
        let bytes = self.shared.bytes.load(Ordering::Relaxed) as f64;
        let seconds = self.started.elapsed().as_secs_f64();
        self.stop();
        if bytes == 0.0 {
            let mut error = self
                .shared
                .last_error
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            return Err(Error::LoadUnavailable {
                url: self.url.clone(),
                reason: error.take().unwrap_or_else(|| "no data transferred".into()),
            });
        }
        Ok(Transferred {
            mbit_per_s: bytes * 8.0 / 1e6 / seconds,
            megabytes: bytes / 1e6,
        })
    }

    fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.workers.clear();
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(agent: &Agent, url: &str, direction: Direction, shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::Relaxed) {
        let result = match direction {
            Direction::Download => download(agent, url, shared),
            Direction::Upload => upload(agent, url, shared),
        };
        if let Err(error) = result
            && !shared.stop.load(Ordering::Relaxed)
        {
            *shared
                .last_error
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(error.to_string());
            thread::sleep(RETRY_DELAY);
        }
    }
}

fn download(agent: &Agent, url: &str, shared: &Shared) -> std::result::Result<(), ureq::Error> {
    let mut body = agent.get(url).call()?.into_body().into_reader();
    let mut buffer = vec![0u8; 64 * 1024];
    while !shared.stop.load(Ordering::Relaxed) {
        match body.read(&mut buffer)? {
            0 => break,
            read => shared.bytes.fetch_add(read as u64, Ordering::Relaxed),
        };
    }
    Ok(())
}

fn upload(agent: &Agent, url: &str, shared: &Arc<Shared>) -> std::result::Result<(), ureq::Error> {
    let body = Zeros {
        left: TRANSFER_BYTES,
        shared: shared.clone(),
    };
    agent
        .post(url)
        .header("content-length", TRANSFER_BYTES.to_string())
        .send(SendBody::from_owned_reader(body))
        .map(drop)
}

struct Zeros {
    left: u64,
    shared: Arc<Shared>,
}

impl Read for Zeros {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.shared.stop.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "load stopped",
            ));
        }
        let count = buffer.len().min(self.left as usize);
        buffer[..count].fill(0);
        self.left -= count as u64;
        self.shared.bytes.fetch_add(count as u64, Ordering::Relaxed);
        Ok(count)
    }
}
