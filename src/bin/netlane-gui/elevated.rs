use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use netlane::{
    error::{Error, Result},
    sys,
};

/// A step that this program does in an elevated copy of itself.
#[derive(Default)]
pub struct Job {
    result: Option<Receiver<Result<()>>>,
}

impl Job {
    pub fn start(&mut self, args: Vec<String>) {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            // Nobody is listening if the window closed meanwhile; the change itself still counts.
            let _ = sender.send(sys::run_elevated(&args));
        });
        self.result = Some(receiver);
    }

    pub fn running(&self) -> bool {
        self.result.is_some()
    }

    /// The result, once.
    pub fn poll(&mut self) -> Option<Result<()>> {
        let result = match self.result.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => {
                Err(Error::Elevated("the step stopped early".into()))
            }
        };
        self.result = None;
        Some(result)
    }
}
