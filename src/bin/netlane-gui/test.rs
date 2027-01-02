use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use chrono::Local;
use eframe::egui;
use netlane::{
    analysis::{Segment, ms, times},
    diagnose::{self, DEFAULT_LOAD_URL, LoadOptions, Options, Report, Step},
    error::{Error, Result},
    i18n::tr,
    profile::Profile,
    target::Target,
    tips,
    trials::{self, Trial},
    verdict::{Kind, Quality},
};

use crate::{Side, motion, remembered, sides, theme, widgets};

pub enum Action {
    None,
    Start,
    OpenFixes,
    Go(tips::Step),
}

enum Message {
    Step(Step),
    Done(Box<Result<Report>>),
}

struct Running {
    messages: Receiver<Message>,
    cancel: Arc<AtomicBool>,
    started: Instant,
    expected: Duration,
    step: Step,
}

enum State {
    Idle,
    Running(Running),
    Done(Box<Report>),
    Failed(String),
}

pub struct Test {
    state: State,
    /// Newest first. `None` until the page is opened.
    trials: Option<Vec<Trial>>,
    /// Date of the earlier test, and how this one differs.
    compared: Option<(String, String)>,
    asked_to_delete: bool,
    game: String,
    with_load: bool,
}

impl Default for Test {
    fn default() -> Self {
        Self {
            state: State::Idle,
            trials: None,
            compared: None,
            asked_to_delete: false,
            game: String::new(),
            with_load: false,
        }
    }
}

impl Test {
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    pub fn start(&mut self, profile: Result<Profile>, server: String) {
        let game = match profile {
            Ok(profile) => Some(profile),
            // The internet connection can be tested without a game.
            Err(Error::NoGameChosen) => None,
            Err(error) => {
                self.state = State::Failed(remembered(error));
                return;
            }
        };
        self.game = game
            .as_ref()
            .map_or_else(String::new, |game| game.name.clone());
        let options = Options {
            idle: Duration::from_secs(30),
            load: self.with_load.then(|| LoadOptions {
                url: std::env::var("NETLANE_LOAD_URL").unwrap_or_else(|_| DEFAULT_LOAD_URL.into()),
                duration: Duration::from_secs(8),
            }),
        };
        let expected = options.expected_duration();
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, messages) = mpsc::channel();
        thread::spawn({
            let cancel = cancel.clone();
            move || {
                let target = if server.is_empty() {
                    game.as_ref()
                        .map_or_else(|| Ok(Target::internet()), Target::from_game)
                } else {
                    Target::manual(&server)
                };
                let result = target.and_then(|target| {
                    diagnose::run(&target, &options, &cancel, &|step| {
                        // The window may already be closed; the test then ends on its own.
                        let _ = sender.send(Message::Step(step));
                    })
                });
                let _ = sender.send(Message::Done(Box::new(result)));
            }
        });
        self.state = State::Running(Running {
            messages,
            cancel,
            started: Instant::now(),
            expected,
            step: Step::Tracing,
        });
    }

    /// Returns true when a test has just ended.
    pub fn poll(&mut self) -> bool {
        let State::Running(running) = &mut self.state else {
            return false;
        };
        loop {
            self.state = match running.messages.try_recv() {
                Ok(Message::Step(step)) => {
                    running.step = step;
                    continue;
                }
                Ok(Message::Done(result)) => match *result {
                    Ok(report) => {
                        let earlier = self.trials.take().unwrap_or_else(load);
                        self.compared = None;
                        self.trials = Some(match Trial::of(&self.game, &report, Local::now()) {
                            Some(now) => {
                                self.compared = now
                                    .compare_with_last(&earlier)
                                    .map(|(before, text)| (date(before), text));
                                trials::save(now).unwrap_or_else(|error| {
                                    remembered(error);
                                    earlier
                                })
                            }
                            None => earlier,
                        });
                        State::Done(Box::new(report))
                    }
                    Err(Error::Cancelled) => State::Idle,
                    Err(error) => State::Failed(remembered(error)),
                },
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => State::Failed(
                    tr("The test ended early. Start it again. If this keeps happening, choose Feedback at the bottom right.")
                        .into(),
                ),
            };
            return true;
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        has_net_mode: bool,
        mut ready: impl FnMut(&mut egui::Ui) -> Option<tips::Step>,
    ) -> Action {
        let mut action = Action::None;
        self.trials.get_or_insert_with(load);
        let mut go = None;
        sides(ui, |ui, side| {
            if side == Side::Right {
                // During a test it would be one more thing that uses the line.
                if !self.running() {
                    go = ready(ui);
                    ui.add_space(14.0);
                }
                self.show_trials(ui);
                return;
            }
            match &self.state {
                State::Idle => {
                    theme::heading(ui, tr("Find out why your game lags"), theme::HEADLINE);
                    theme::muted(
                        ui,
                        tr("Start the test during a match or in the game world, not in a menu."),
                    );
                    ui.add_space(8.0);
                    action = start_controls(ui, &mut self.with_load, tr("Start test"));
                }
                State::Running(running) => show_running(ui, running),
                State::Failed(error) => {
                    theme::heading(ui, tr("We couldn't finish the test"), theme::HEADLINE);
                    ui.label(error);
                    ui.add_space(8.0);
                    action = start_controls(ui, &mut self.with_load, tr("Start test again"));
                }
                State::Done(report) => {
                    action = show_report(ui, report, has_net_mode, self.compared.as_ref());
                    ui.add_space(12.0);
                    if let Action::Start =
                        start_controls(ui, &mut self.with_load, tr("Start test again"))
                    {
                        action = Action::Start;
                    }
                }
            }
        });
        self.ask(ui.ctx());
        go.map_or(action, Action::Go)
    }

    fn show_trials(&mut self, ui: &mut egui::Ui) {
        const SHOWN: usize = 12;
        let trials = self.trials.as_deref().unwrap_or_default();
        if trials.is_empty() {
            return;
        }
        widgets::card(ui, |ui| {
            theme::heading(ui, tr("Your tests"), theme::SECTION);
            egui::Grid::new("trials")
                .num_columns(6)
                .spacing([20.0, 8.0])
                .show(ui, |ui| {
                    for title in [
                        tr("Date"),
                        tr("Game"),
                        tr("VPN"),
                        tr("Ping"),
                        tr("Lost"),
                        tr("Lag"),
                    ] {
                        ui.label(egui::RichText::new(title).color(theme::MUTED));
                    }
                    ui.end_row();
                    for trial in trials.iter().take(SHOWN) {
                        ui.label(date(trial));
                        ui.label(if trial.game.is_empty() {
                            tr("Internet only")
                        } else {
                            &trial.game
                        });
                        ui.label(trial.vpn.as_deref().unwrap_or(tr("none")));
                        let ping = egui::RichText::new(ms(trial.ping))
                            .color(theme::quality(Quality::of(trial.ping)));
                        ui.label(ping).on_hover_text(if trial.to_server {
                            tr("To the game server")
                        } else {
                            tr("To the internet")
                        });
                        ui.label(format!("{:.1}%", trial.lost_percent));
                        ui.label(match trial.lags {
                            0 => tr("none").into(),
                            count => times(count),
                        });
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            if ui.button(tr("Delete tests")).clicked() {
                self.asked_to_delete = true;
            }
        });
    }

    fn ask(&mut self, ctx: &egui::Context) {
        if !self.asked_to_delete {
            return;
        }
        let answer = widgets::confirm(
            ctx,
            tr("Delete all tests?"),
            tr(
                "All test results are deleted, and the next test has nothing to compare with. This can't be undone.",
            ),
            tr("Delete tests"),
        );
        match answer {
            None => return,
            Some(false) => {}
            Some(true) => {
                let message = match trials::delete_all() {
                    Ok(()) => tr("Tests deleted").to_owned(),
                    Err(error) => tr!(
                        "We couldn't delete this. {reason}",
                        reason = remembered(error)
                    ),
                };
                self.trials = None;
                self.compared = None;
                widgets::toast(ctx, message);
            }
        }
        self.asked_to_delete = false;
    }
}

/// Without the earlier tests, only the comparison is missing.
fn load() -> Vec<Trial> {
    trials::load().unwrap_or_else(|error| {
        remembered(error);
        Vec::new()
    })
}

fn date(trial: &Trial) -> String {
    trial
        .at()
        .map_or_else(String::new, |at| at.format(tr("%d %b, %H:%M")).to_string())
}

fn start_controls(ui: &mut egui::Ui, with_load: &mut bool, label: &str) -> Action {
    widgets::switch(ui, with_load, tr("Include downloads and uploads"));
    theme::muted(
        ui,
        if *with_load {
            tr(
                "Takes about 55 seconds and uses a lot of data: about 280 MB at 100 Mbit/s, and more on faster connections.",
            )
        } else {
            tr("Takes about 35 seconds and uses very little data.")
        },
    );
    ui.add_space(6.0);
    if ui.add(theme::primary(label)).clicked() {
        Action::Start
    } else {
        Action::None
    }
}

fn show_running(ui: &mut egui::Ui, running: &Running) {
    if motion::in_use(ui) {
        ui.ctx().request_repaint_after(motion::FRAME);
    }
    let gone = running.started.elapsed();
    let part = gone.as_secs_f32() / running.expected.as_secs_f32();
    let left = running.expected.saturating_sub(gone).as_secs();
    ui.horizontal(|ui| {
        // Lossy lines take longer than planned, so the ring waits just short of the end.
        let text = if left > 0 {
            format!("{left} s")
        } else {
            tr("soon").into()
        };
        widgets::ring(ui, part.min(0.98), &text);
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.add_space(34.0);
            theme::heading(ui, &running.step.to_string(), theme::HEADLINE);
            theme::muted(
                ui,
                tr("Keep playing as usual. You'll be notified when the test is done."),
            );
        });
    });
    ui.add_space(6.0);
    let cancelled = running.cancel.load(Ordering::Relaxed);
    let label = if cancelled {
        tr("Cancelling...")
    } else {
        tr("Cancel test")
    };
    if ui
        .add_enabled(!cancelled, egui::Button::new(label))
        .clicked()
    {
        running.cancel.store(true, Ordering::Relaxed);
    }
}

fn show_report(
    ui: &mut egui::Ui,
    report: &Report,
    has_net_mode: bool,
    compared: Option<&(String, String)>,
) -> Action {
    let mut action = Action::None;
    if report.findings.is_empty() {
        theme::heading(ui, tr("No result"), theme::HEADLINE);
    }
    for (index, finding) in report.findings.iter().enumerate() {
        let size = if index == 0 {
            theme::HEADLINE
        } else {
            theme::SECTION
        };
        theme::heading(ui, finding.kind.title(), size);
        theme::muted(ui, &finding.evidence);
        ui.add(egui::Label::new(finding.kind.action()).wrap());
        let link = match finding.kind {
            Kind::UploadBloat => Some(tr("Open Optimize")),
            Kind::Clean if has_net_mode => Some(tr("Change network mode")),
            _ => None,
        };
        if link.is_some_and(|text| ui.button(text).clicked()) {
            action = Action::OpenFixes;
        }
        ui.add_space(14.0);
    }

    if let Some((date, compared)) = compared {
        let title = tr!("Compared with your test from {date}", date = date);
        theme::heading(ui, &title, theme::SECTION);
        ui.add(egui::Label::new(compared).wrap());
        ui.add_space(14.0);
    }

    for warning in &report.warnings {
        ui.add(egui::Label::new(warning).wrap());
    }

    ui.horizontal(|ui| {
        if ui
            .button(tr("Copy report"))
            .on_hover_text(tr("For your internet provider or a person who helps you"))
            .clicked()
        {
            ui.ctx().copy_text(report.to_string());
            widgets::toast(ui.ctx(), tr("Report copied. Paste it into a message."));
        }
    });
    egui::CollapsingHeader::new(tr("Technical details")).show(ui, |ui| show_details(ui, report));
    action
}

/// The only place in the window for technical words.
fn show_details(ui: &mut egui::Ui, report: &Report) {
    theme::muted(ui, &report.target);
    egui::Grid::new("measurements")
        .num_columns(6)
        .spacing([28.0, 6.0])
        .show(ui, |ui| {
            for title in [
                tr("Up to"),
                tr("Typical"),
                tr("Slowest 5%"),
                tr("Jitter"),
                tr("Lost"),
                tr("Spikes caused"),
            ] {
                ui.label(egui::RichText::new(title).color(theme::MUTED));
            }
            ui.end_row();
            for segment in Segment::ALL {
                ui.label(match segment {
                    Segment::Lan => tr("Router"),
                    Segment::Isp => tr("ISP"),
                    Segment::Remote => tr("Server"),
                });
                match report.idle.summary(segment) {
                    Some(s) => {
                        ui.label(ms(s.median));
                        ui.label(ms(s.p95));
                        ui.label(ms(s.jitter));
                        ui.label(if report.idle.throttles_ping(segment) {
                            tr("ignores some pings").into()
                        } else {
                            format!("{:.1}%", s.loss_pct)
                        });
                        ui.label(report.idle.spikes(segment).to_string());
                    }
                    None => {
                        ui.label(tr("doesn't answer"));
                    }
                }
                ui.end_row();
            }
        });
    for (name, result) in [
        (tr("a download"), &report.download),
        (tr("an upload"), &report.upload),
    ] {
        if let Some(result) = result {
            ui.label(tr!(
                "During {name} at {speed} Mbit/s: {ping} to the server, {lost}% lost",
                name = name,
                speed = format!("{:.0}", result.moved.mbit_per_s),
                ping = ms(result.latency.median),
                lost = format!("{:.1}", result.latency.loss_pct)
            ));
        }
    }
    egui::CollapsingHeader::new(tr("Route")).show(ui, |ui| {
        egui::Grid::new("hops")
            .num_columns(3)
            .spacing([28.0, 6.0])
            .show(ui, |ui| {
                for hop in &report.path.hops {
                    ui.label(hop.ttl.to_string());
                    ui.label(hop.address.to_string());
                    ui.label(ms(hop.best_ms));
                    ui.end_row();
                }
            });
        if !report.path.reached {
            theme::muted(
                ui,
                tr("The server doesn't answer pings, so the last hop that answers was measured."),
            );
        }
    });
}
