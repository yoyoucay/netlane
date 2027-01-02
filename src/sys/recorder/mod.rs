//! Takes the picture and the sound of a game from Windows, and encodes both.
//!
//! Windows hands over the picture of the window itself, as it does for other recording programs.
//! Nothing is added to the game.

mod codec;
mod picture;
mod sound;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use crate::{
    error::{Error, Result},
    i18n::tr,
    stream::{Job, Setup, Sink, Trouble},
};

/// What the threads share.
#[derive(Clone)]
struct Common {
    stop: Arc<AtomicBool>,
    problem: Arc<Mutex<Option<Trouble>>>,
    begin: Instant,
    sink: Sink,
}

impl Common {
    fn is_over(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn fail(&self, reason: Trouble) {
        let mut problem = self.problem.lock().unwrap_or_else(PoisonError::into_inner);
        problem.get_or_insert(reason);
        self.stop.store(true, Ordering::Relaxed);
    }

    fn time(&self) -> Duration {
        self.begin.elapsed()
    }
}

/// Runs until it is dropped.
pub struct Recorder {
    common: Common,
    threads: Vec<JoinHandle<()>>,
    setup: Setup,
}

impl Recorder {
    /// Returns once the first picture and the encoders are ready.
    pub fn start(job: &Job, sink: Sink) -> Result<Self> {
        const PATIENCE: Duration = Duration::from_secs(15);
        let mut this = Self {
            common: Common {
                stop: Arc::default(),
                problem: Arc::default(),
                begin: Instant::now(),
                sink,
            },
            threads: Vec::new(),
            setup: Setup::default(),
        };
        let (ready, answer) = mpsc::channel();
        let (common, pictures) = (this.common.clone(), job.clone());
        this.threads.push(thread::spawn(move || {
            let _com = Com::start();
            picture::run(&pictures, &common, &ready);
        }));
        let picture = answer.recv_timeout(PATIENCE).map_err(|_| too_slow())??;
        let (ready, answer) = mpsc::channel();
        let (common, sounds) = (this.common.clone(), job.sound);
        this.threads.push(thread::spawn(move || {
            let _com = Com::start();
            sound::run(sounds, picture.process, &common, &ready);
        }));
        this.setup = Setup {
            silent: answer.recv_timeout(PATIENCE).map_err(|_| too_slow())?,
            ..picture.setup
        };
        Ok(this)
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Why it ended by itself.
    pub fn problem(&self) -> Option<Trouble> {
        let problem = &self.common.problem;
        problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.common.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn too_slow() -> Error {
    Error::Recording("no answer from Windows".into())
}

/// Of Windows, with the step that failed.
fn failed(step: &'static str) -> impl Fn(windows::core::Error) -> Error {
    move |error| {
        Error::Recording(format!(
            "{step}: {} (0x{:08X})",
            error.message(),
            error.code().0
        ))
    }
}

fn game_closed() -> String {
    tr("The window of your game is gone, so we ended the stream.").into()
}

struct Com(bool);

impl Com {
    fn start() -> Self {
        // SAFETY: undone on the same thread when this is dropped, and only if it worked.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: belongs to the call in `start`.
            unsafe { CoUninitialize() };
        }
    }
}
