#![cfg_attr(windows, windows_subsystem = "windows")]

//! Netlane Livestream: the game on YouTube or Twitch.

mod games;

use std::{
    process::ExitCode,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{self, UserAttentionType, ViewportCommand, vec2};
use games::Games;
use netlane::{
    error::Result,
    extras::Extra,
    i18n::tr,
    stream::{
        Broadcast, Job, Quality, Service, Setup, Sound, Trouble,
        rtmp::Address,
        trial::{self, Trial},
    },
    ui::{self, theme, widgets},
};
use serde::{Deserialize, Serialize};

const SETTINGS: &str = "stream";
const TRIAL: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    ui::run(Extra::Livestream, vec2(640.0, 720.0), Window::new)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Form {
    service: Service,
    /// For a service that netlane does not know.
    server: String,
    quality: Quality,
    sound: Sound,
}

enum State {
    Idle,
    Trying(Receiver<Result<Trial>>),
    Starting(Receiver<Result<Broadcast>>),
    Online(Box<Broadcast>, Instant),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    Start,
    /// The player closes the window while the stream is online.
    Close,
}

struct Window {
    form: Form,
    games: Games,
    key: String,
    keep: bool,
    /// The service whose key is in `key`.
    key_of: Option<Service>,
    state: State,
    question: Option<Question>,
    /// The player has agreed that closing ends the stream.
    may_close: bool,
    trial: Option<Trial>,
    problem: Option<Trouble>,
}

/// Work on another thread that ends with one answer.
fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Receiver<Result<T>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

impl Window {
    fn new(context: &eframe::CreationContext<'_>) -> Self {
        Self {
            form: context
                .storage
                .and_then(|storage| eframe::get_value(storage, SETTINGS))
                .unwrap_or_default(),
            games: Games::new(),
            key: String::new(),
            keep: false,
            key_of: None,
            state: State::Idle,
            question: None,
            may_close: false,
            trial: None,
            problem: None,
        }
    }

    /// Ends the stream without holding up the window.
    fn end(&mut self) {
        if let State::Online(broadcast, _) = std::mem::replace(&mut self.state, State::Idle) {
            thread::spawn(move || drop(broadcast));
        }
    }

    fn job(&self) -> Option<Job> {
        Some(Job {
            programs: self.games.chosen()?.processes.clone(),
            plan: self.form.quality.plan(),
            sound: self.form.sound,
        })
    }

    fn start(&mut self) {
        let Some(job) = self.job() else {
            return;
        };
        self.problem = None;
        self.trial = None;
        let server = self.form.service.server().unwrap_or(&self.form.server);
        let address = match Address::parse(server, &self.key) {
            Ok(address) => address,
            Err(error) => {
                self.problem = Some(error.into());
                return;
            }
        };
        if self.keep
            && let Err(error) = self.form.service.keep_key(&self.key)
        {
            self.problem = Some(error.into());
        }
        self.state = State::Starting(in_background(move || Broadcast::start(&job, address)));
    }

    fn show_form(&mut self, ui: &mut egui::Ui) {
        theme::small(ui, tr("Game"));
        self.games.show(ui);
        self.show_service(ui);
        theme::small(ui, tr("Picture"));
        ui.horizontal_wrapped(|ui| {
            for quality in Quality::ALL {
                if widgets::chip(ui, self.form.quality == quality, quality.name()).clicked() {
                    self.form.quality = quality;
                }
            }
        });
        theme::muted(
            ui,
            tr!(
                "Needs an upload speed of at least {speed} Mbit/s, so that your game still has room.",
                speed = self.form.quality.needs_mbit()
            ),
        );
        theme::small(ui, tr("Sound"));
        ui.horizontal_wrapped(|ui| {
            for sound in Sound::ALL {
                if widgets::chip(ui, self.form.sound == sound, sound.name()).clicked() {
                    self.form.sound = sound;
                }
            }
        });
        if self.form.sound == Sound::Everything {
            theme::muted(ui, tr("Viewers also hear calls, messages and music."));
        }
        ui.add_space(8.0);
        self.show_buttons(ui);
    }

    fn show_buttons(&mut self, ui: &mut egui::Ui) {
        let has_game = self.games.chosen().is_some();
        ui.horizontal_wrapped(|ui| {
            let ready = has_game && !self.key.trim().is_empty();
            if ui
                .add_enabled(ready, theme::primary(tr("Start stream")))
                .on_disabled_hover_text(tr("Open your game and enter your stream key first."))
                .clicked()
            {
                self.question = Some(Question::Start);
            }
            if ui
                .add_enabled(has_game, egui::Button::new(tr("Test without streaming")))
                .on_disabled_hover_text(tr("Open your game first."))
                .clicked()
                && let Some(job) = self.job()
            {
                self.problem = None;
                self.trial = None;
                self.state = State::Trying(in_background(move || trial::run(&job, TRIAL)));
            }
        });
        theme::muted(
            ui,
            tr("The test records your game for a few seconds. It sends and saves nothing."),
        );
        if let Some(trial) = &self.trial {
            show_trial(ui, trial);
        }
    }

    fn show_service(&mut self, ui: &mut egui::Ui) {
        theme::small(ui, tr("Where to"));
        ui.horizontal_wrapped(|ui| {
            for service in Service::ALL {
                if widgets::chip(ui, self.form.service == service, service.name()).clicked() {
                    self.form.service = service;
                }
            }
        });
        if self.key_of != Some(self.form.service) {
            self.key = self.form.service.kept_key();
            self.keep = !self.key.is_empty();
            self.key_of = Some(self.form.service);
        }
        let field = |text, hint| {
            egui::TextEdit::singleline(text)
                .desired_width(300.0)
                .margin(egui::Margin::symmetric(8, 6))
                .hint_text(hint)
        };
        if self.form.service == Service::Other {
            theme::small(ui, tr("Address"));
            ui.add(field(&mut self.form.server, "rtmps://example.com/live"));
        }
        theme::small(ui, tr("Stream key"));
        ui.horizontal_wrapped(|ui| {
            ui.add(field(&mut self.key, "").password(true));
            if let Some(page) = self.form.service.key_page()
                && ui.button(tr("Get stream key")).clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(page));
            }
        });
        if widgets::switch(ui, &mut self.keep, tr("Remember the key on this PC")).changed()
            && !self.keep
        {
            self.problem = self.form.service.keep_key("").err().map(Trouble::from);
        }
        theme::muted(
            ui,
            tr("The key is like a password. Anyone who has it can stream in your name."),
        );
    }

    fn ask(&mut self, ctx: &egui::Context, question: Question) {
        let answer = match question {
            Question::Start => {
                let game = self.games.chosen().map_or("", |game| &game.name);
                let text = tr!(
                    "Everyone who can open your stream sees and hears {game} from now on. Messages that other players write in the game are visible too.",
                    game = game
                );
                widgets::confirm(ctx, tr("Start the stream?"), &text, tr("Start stream"))
            }
            Question::Close => widgets::confirm(
                ctx,
                tr("End the stream?"),
                tr("Closing this window ends your stream for all viewers."),
                tr("End stream"),
            ),
        };
        let Some(answer) = answer else {
            return;
        };
        self.question = None;
        match question {
            _ if !answer => {}
            Question::Start => self.start(),
            Question::Close => {
                // The stream ends with this window, before the program does.
                self.may_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Takes what the other threads have finished.
    fn poll(&mut self, ctx: &egui::Context) {
        let mut next = None;
        match &self.state {
            State::Idle => {}
            State::Trying(answer) => match answer.try_recv() {
                Err(TryRecvError::Empty) => {}
                done => {
                    match done {
                        Ok(Ok(trial)) => {
                            self.problem.clone_from(&trial.problem);
                            self.trial = Some(trial);
                        }
                        Ok(Err(error)) => self.problem = Some(error.into()),
                        Err(_) => {}
                    }
                    next = Some(State::Idle);
                }
            },
            State::Starting(answer) => match answer.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(broadcast)) => {
                    next = Some(State::Online(Box::new(broadcast), Instant::now()));
                }
                done => {
                    self.problem = done.ok().and_then(Result::err).map(Trouble::from);
                    next = Some(State::Idle);
                }
            },
            State::Online(broadcast, _) => {
                if let Some(problem) = broadcast.problem() {
                    self.problem = Some(problem);
                    self.question = None;
                    self.end();
                    // Lets the icon in the taskbar blink while the player is in the game.
                    let blink = UserAttentionType::Critical;
                    ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(blink));
                }
            }
        }
        if let Some(next) = next {
            self.state = next;
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        const LOOK_EVERY: Duration = Duration::from_millis(300);
        self.poll(ctx);
        if matches!(self.state, State::Idle) {
            self.games.look();
        }
        let is_busy = matches!(self.state, State::Starting(_) | State::Online(..));
        if is_busy && !self.may_close && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.question = Some(Question::Close);
        }
        ctx.request_repaint_after(LOOK_EVERY);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        ui::page(ui, |ui| {
            theme::heading(ui, tr("Livestream"), theme::HEADLINE);
            if !cfg!(windows) {
                ui.label(tr("This only works on Windows."));
                return;
            }
            match &self.state {
                State::Idle => self.show_form(ui),
                State::Trying(_) => waiting(ui, tr("Recording your game...")),
                State::Starting(_) => waiting(ui, tr("Starting the stream...")),
                State::Online(broadcast, since) => {
                    if show_online(ui, broadcast, since.elapsed()) {
                        self.end();
                    }
                }
            }
            if let Some(problem) = &self.problem {
                ui.add_space(6.0);
                ui.label(&problem.text);
                if !problem.detail.is_empty() {
                    theme::muted(ui, &problem.detail);
                }
            }
        });
        if let Some(question) = self.question {
            self.ask(ui.ctx(), question);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS, &self.form);
    }
}

fn waiting(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}

/// What the player should know about the encoder and the sound.
fn show_setup(ui: &mut egui::Ui, setup: &Setup) {
    if setup.on_processor {
        ui.label(tr("Your graphics card doesn't help with the stream, so the game can lose FPS. Update the graphics driver."));
    }
    if setup.silent {
        ui.label(tr(
            "Windows doesn't give us the sound of this game, so the stream has no sound.",
        ));
    }
}

fn show_trial(ui: &mut egui::Ui, trial: &Trial) {
    if trial.problem.is_some() {
        return;
    }
    ui.add_space(6.0);
    let (color, result) = if trial.pictures > 0 && trial.key_pictures > 0 {
        (theme::GOOD, tr("Your PC can stream this game."))
    } else {
        (
            theme::BAD,
            tr(
                "The test got no picture of your game. Bring the game to the front, then try again.",
            ),
        )
    };
    ui.label(egui::RichText::new(result).color(color));
    show_setup(ui, &trial.setup);
    theme::muted(ui, trial.technical());
}

/// Returns true when the player ends the stream.
fn show_online(ui: &mut egui::Ui, broadcast: &Broadcast, since: Duration) -> bool {
    /// One picture in this many may be missing before we say something.
    const TOLERATED: u64 = 50;
    let health = broadcast.health();
    ui.horizontal(|ui| {
        widgets::pulse(ui, theme::BAD);
        let text = tr!("Live for {minutes} min", minutes = since.as_secs() / 60);
        ui.label(egui::RichText::new(text).font(theme::strong(theme::SECTION)));
    });
    ui.label(tr!(
        "Sending {speed} Mbit/s, {dropped} pictures left out",
        speed = format!("{:.1}", health.mbit),
        dropped = health.dropped
    ));
    if health.dropped * TOLERATED > health.sent + health.dropped {
        ui.label(tr("Your upload is too slow for this picture. End the stream, choose a smaller picture, then start again."));
    }
    show_setup(ui, broadcast.setup());
    ui.add_space(6.0);
    ui.add(theme::primary(tr("End stream"))).clicked()
}
