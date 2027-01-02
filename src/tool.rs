//! A program by others that netlane starts for the player and stops again.

use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

/// Dropping it stops the program.
pub struct Tool {
    child: Child,
    output: Arc<Mutex<String>>,
}

/// What is left of a program that has ended.
pub struct End {
    pub success: bool,
    pub output: String,
}

impl Tool {
    pub fn start(command: &mut Command) -> io::Result<Self> {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let output = Arc::<Mutex<String>>::default();
        let streams: [Option<Box<dyn Read + Send>>; 2] = [
            child.stdout.take().map(|s| Box::new(s) as _),
            child.stderr.take().map(|s| Box::new(s) as _),
        ];
        for stream in streams.into_iter().flatten() {
            let output = Arc::clone(&output);
            thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(io::Result::ok) {
                    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
                    output.push_str(&line);
                    output.push('\n');
                }
            });
        }
        Ok(Self { child, output })
    }

    pub fn process(&self) -> u32 {
        self.child.id()
    }

    /// `None` while it runs.
    pub fn ended(&mut self) -> Option<End> {
        let status = self.child.try_wait().ok().flatten()?;
        let output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        Some(End {
            success: status.success(),
            output: output.clone(),
        })
    }

    pub fn stop(&mut self) {
        // We have started it ourselves, and it has nothing to save.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        self.stop();
    }
}
