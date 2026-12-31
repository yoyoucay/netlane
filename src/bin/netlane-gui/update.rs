//! Finds a newer version and installs it on a click.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use chrono::Local;
use eframe::egui;
use netlane::{
    error::{Error, Result},
    report,
    update::{self, Update},
};

use crate::{theme, widgets};

const DAY: i64 = 24 * 60 * 60;

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Looking {
        result: Receiver<Result<Option<Update>>>,
        /// Whether the player clicked, and so waits for an answer.
        asked: bool,
    },
    Found(Update),
    Installing {
        result: Receiver<Result<()>>,
        received: Arc<AtomicU64>,
        update: Update,
    },
    /// The setup runs and will close this program.
    Started,
}

pub struct Updater {
    state: State,
    /// Seconds since 1970.
    pub looked: i64,
}

fn ended_early() -> Error {
    Error::Update("it stopped early".into())
}

/// Failures of the connection have technical names, which only help whoever reads the report.
fn for_player(error: &Error) -> String {
    match error {
        Error::Update(_) => {
            "The update did not work. Check your internet and try again a little later".into()
        }
        clear => clear.to_string(),
    }
}

impl Updater {
    pub fn new(looked: i64) -> Self {
        Self {
            state: State::Idle,
            looked,
        }
    }

    fn look(&mut self, asked: bool) {
        let (sender, result) = mpsc::channel();
        thread::spawn(move || {
            // The window may be closed by now; then nobody needs the result.
            let _ = sender.send(update::check());
        });
        self.looked = Local::now().timestamp();
        self.state = State::Looking { result, asked };
    }

    fn install(&mut self, update: Update) {
        let (sender, result) = mpsc::channel();
        let received = Arc::<AtomicU64>::default();
        thread::spawn({
            let (update, received) = (update.clone(), Arc::clone(&received));
            move || {
                let _ = sender.send(update.install(&received));
            }
        });
        self.state = State::Installing {
            result,
            received,
            update,
        };
    }

    /// `daily` is whether to look without being asked.
    pub fn poll(&mut self, ctx: &egui::Context, daily: bool) {
        // A clock that was set back must not stop the search for years.
        let since = (Local::now().timestamp() - self.looked).abs();
        if daily && cfg!(windows) && since >= DAY && matches!(self.state, State::Idle) {
            self.look(false);
        }
        match &self.state {
            State::Looking { result, asked } => {
                let (answer, asked) = match result.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => (Err(ended_early()), *asked),
                    Ok(answer) => (answer, *asked),
                };
                self.state = match answer {
                    Ok(Some(update)) => State::Found(update),
                    Ok(None) => {
                        if asked {
                            widgets::toast(ctx, "You have the newest version");
                        }
                        State::Idle
                    }
                    Err(error) => {
                        report::remember(&error);
                        if asked {
                            widgets::toast(ctx, for_player(&error));
                        }
                        State::Idle
                    }
                };
            }
            State::Installing { result, update, .. } => {
                let answer = match result.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => Err(ended_early()),
                    Ok(answer) => answer,
                };
                self.state = match answer {
                    Ok(()) => State::Started,
                    Err(error) => {
                        report::remember(&error);
                        widgets::toast(ctx, for_player(&error));
                        State::Found(update.clone())
                    }
                };
            }
            State::Idle | State::Found(_) | State::Started => {}
        }
    }

    /// Part of the line at the bottom of every page.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        match &self.state {
            State::Idle => {
                let text = egui::RichText::new("Look for updates").small();
                let button = egui::Button::new(text).frame_when_inactive(false);
                if ui.add(button).clicked() {
                    self.look(true);
                }
            }
            State::Looking { .. } => {
                theme::small(ui, "Looking for updates");
            }
            State::Found(update) if cfg!(windows) => {
                let label = format!("Update to {}", update.version);
                let clicked = ui
                    .add(theme::primary(&label))
                    .on_hover_text("netlane closes, updates itself and opens again. Your games, settings and history stay.")
                    .clicked();
                if clicked {
                    let update = update.clone();
                    self.install(update);
                }
            }
            State::Found(update) => {
                theme::small(ui, &format!("Version {} is out", update.version));
            }
            State::Installing {
                received, update, ..
            } => {
                let part = received.load(Ordering::Relaxed) as f32 / update.size.max(1) as f32;
                let size = egui::vec2(120.0, 6.0);
                widgets::bar(ui, egui::Id::new("update"), size, part, theme::GOOD);
                theme::small(ui, &format!("Downloading version {}", update.version));
            }
            State::Started => {
                theme::small(ui, "Updating. netlane opens again in a moment");
            }
        }
    }
}
