//! What goes on while the window is closed: the icon beside the clock, and alerts during a game.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use eframe::egui::{self, ViewportCommand, ViewportId};
use netlane::{
    alerts::{Alert, Alerts},
    analysis::Segment,
    gpu::{Heat, Snapshot},
    profile::Profile,
    sys::{self, Tray, TrayEvent},
};
use serde::{Deserialize, Serialize};

use crate::theme;

const LOOK_FOR_GAME: Duration = Duration::from_secs(5);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    alerts: bool,
    sound: bool,
    keep_running: bool,
    /// The player has been told once where the window went.
    explained: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            alerts: true,
            sound: true,
            keep_running: true,
            explained: false,
        }
    }
}

#[derive(Default)]
struct Shared {
    quit: AtomicBool,
    hidden: AtomicBool,
}

pub struct Background {
    pub form: Form,
    /// `None` where the system has no such icon. Then nothing here has an effect.
    tray: Option<Tray>,
    shared: Arc<Shared>,
    alerts: Alerts,
    playing: bool,
    looked: Option<Instant>,
}

impl Background {
    pub fn new(ctx: &egui::Context, form: Form) -> Self {
        let shared = Arc::<Shared>::default();
        let tray = Tray::start({
            let (ctx, shared) = (ctx.clone(), Arc::clone(&shared));
            move |event| {
                let send = |command| ctx.send_viewport_cmd_to(ViewportId::ROOT, command);
                match event {
                    TrayEvent::Open => {
                        shared.hidden.store(false, Ordering::Relaxed);
                        send(ViewportCommand::Visible(true));
                        send(ViewportCommand::Minimized(false));
                        send(ViewportCommand::Focus);
                    }
                    TrayEvent::Quit => {
                        shared.quit.store(true, Ordering::Relaxed);
                        send(ViewportCommand::Close);
                    }
                }
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
        Self {
            form,
            tray,
            shared,
            alerts: Alerts::default(),
            playing: false,
            looked: None,
        }
    }

    pub fn hidden(&self) -> bool {
        self.shared.hidden.load(Ordering::Relaxed)
    }

    /// Keeps the program running when only the window was closed.
    pub fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested())
            || self.shared.quit.load(Ordering::Relaxed)
            || !self.form.keep_running
        {
            return;
        }
        let Some(tray) = self.tray.as_ref().filter(|t| t.is_shown()) else {
            return;
        };
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.shared.hidden.store(true, Ordering::Relaxed);
        if !self.form.explained {
            self.form.explained = true;
            tray.notify(
                "netlane keeps running",
                "Click its icon beside the clock to open it, or right-click it to quit.",
                false,
            );
        }
    }

    /// True while alerts are on and the game is open.
    pub fn watching(&self) -> bool {
        self.tray.is_some() && self.form.alerts && self.playing
    }

    pub fn spike(&mut self, cause: Segment) {
        self.alerts.spike(Instant::now(), cause);
    }

    pub fn new_server(&mut self) {
        self.alerts.new_server();
    }

    pub fn game_changed(&mut self) {
        self.alerts = Alerts::default();
        self.looked = None;
    }

    /// `card` is `None` until the graphics card was read for the first time.
    pub fn update(&mut self, profile: Option<&Profile>, card: Option<Snapshot>) {
        let now = Instant::now();
        let Some(tray) = self.tray.as_ref().filter(|_| self.form.alerts) else {
            return;
        };
        if self.looked.is_none_or(|at| now - at >= LOOK_FOR_GAME) {
            self.looked = Some(now);
            self.playing = profile.is_some_and(|p| {
                sys::find_processes(&p.processes).is_ok_and(|found| !found.is_empty())
            });
        }
        if !self.playing {
            self.alerts = Alerts::default();
            return;
        }
        if let Some(Snapshot { card, .. }) = card {
            let hot = card
                .ok()
                .flatten()
                .filter(|reading| reading.heat() == Some(Heat::Hot))
                .and_then(|reading| reading.hottest());
            self.alerts.heat(now, hot);
        }
        if let Some(Alert { title, text }) = self.alerts.due(now) {
            tray.notify(title, &text, self.form.sound);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let Some(tray) = &self.tray else { return };
        theme::heading(ui, "While you play", theme::HEADLINE);
        ui.checkbox(
            &mut self.form.alerts,
            "Tell me when it lags or my graphics card gets hot",
        );
        theme::muted(
            ui,
            "Only while the game is open, and at most once a minute. You also learn what to do about it.",
        );
        ui.add_enabled_ui(self.form.alerts, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.form.sound, "With a sound");
                if ui.button("Try it").clicked() {
                    tray.notify(
                        "This is how netlane talks to you",
                        "When it lags, you read here why, and what to do.",
                        self.form.sound,
                    );
                }
            });
        });
        theme::muted(
            ui,
            "In full-screen games, Windows usually shows messages only after the game. You still hear the sound.",
        );
        ui.add_space(6.0);
        ui.checkbox(
            &mut self.form.keep_running,
            "Keep running when I close the window",
        );
        theme::muted(
            ui,
            "netlane then waits as a small icon beside the clock. Right-click the icon to quit.",
        );
        ui.add_space(26.0);
    }
}
