use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use netlane::{
    analysis::{Segment, ms},
    diagnose::{self, DEFAULT_LOAD_URL, LoadOptions, Options, Report, Step},
    error::{Error, Result},
    profile::Profile,
    target::Target,
    verdict::Kind,
};

use crate::{column, theme};

pub enum Action {
    None,
    Start,
    OpenFixes,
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
    /// Result of the last finished test, to compare the next one with.
    last: Option<Outcome>,
    compared: Option<String>,
    with_load: bool,
}

struct Outcome {
    target: String,
    ping: f64,
    lost: f64,
    spikes: usize,
}

impl Outcome {
    fn of(report: &Report) -> Option<Self> {
        let server = report.idle.summary(Segment::Remote)?;
        Some(Self {
            target: report.target.clone(),
            ping: server.median,
            lost: server.loss_pct,
            spikes: Segment::ALL
                .into_iter()
                .map(|s| report.idle.spikes(s))
                .sum(),
        })
    }

    /// Two servers cannot be compared, so another target gives nothing.
    fn compare(&self, before: &Self) -> Option<String> {
        (self.target == before.target).then(|| {
            format!(
                "Ping {} before, {} now. Lag spikes {} before, {} now. Lost {:.1}% before, {:.1}% now.",
                ms(before.ping),
                ms(self.ping),
                before.spikes,
                self.spikes,
                before.lost,
                self.lost
            )
        })
    }
}

impl Default for Test {
    fn default() -> Self {
        Self {
            state: State::Idle,
            last: None,
            compared: None,
            with_load: false,
        }
    }
}

impl Test {
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    pub fn start(&mut self, profile: Result<Profile>, server: String) {
        let profile = match profile {
            Ok(profile) => profile,
            Err(error) => {
                self.state = State::Failed(error.to_string());
                return;
            }
        };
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
                    Target::from_game(&profile)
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
                        let now = Outcome::of(&report);
                        self.compared = self
                            .last
                            .take()
                            .zip(now.as_ref())
                            .and_then(|(before, now)| now.compare(&before));
                        self.last = now;
                        State::Done(Box::new(report))
                    }
                    Err(Error::Cancelled) => State::Idle,
                    Err(error) => State::Failed(error.to_string()),
                },
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => State::Failed("the test stopped early".into()),
            };
            return true;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, has_net_mode: bool) -> Action {
        let mut action = Action::None;
        column(ui, |ui| match &self.state {
            State::Idle => {
                theme::heading(ui, "Find where the lag starts", theme::HEADLINE);
                theme::muted(
                    ui,
                    "Start this during a match or in a game zone, not in menus, so the real server gets measured.",
                );
                ui.add_space(8.0);
                action = start_controls(ui, &mut self.with_load, "Run test");
            }
            State::Running(running) => show_running(ui, running),
            State::Failed(error) => {
                theme::heading(ui, "The test did not finish", theme::HEADLINE);
                ui.label(error);
                ui.add_space(8.0);
                action = start_controls(ui, &mut self.with_load, "Run test again");
            }
            State::Done(report) => {
                action = show_report(ui, report, has_net_mode, self.compared.as_deref());
                ui.add_space(12.0);
                if let Action::Start = start_controls(ui, &mut self.with_load, "Run test again") {
                    action = Action::Start;
                }
            }
        });
        action
    }
}

fn start_controls(ui: &mut egui::Ui, with_load: &mut bool, label: &str) -> Action {
    ui.checkbox(with_load, "Also test while the line is busy");
    theme::muted(
        ui,
        if *with_load {
            "Takes about 55 seconds. Uses roughly 280 MB on a 100 Mbit/s line, more on faster ones."
        } else {
            "Takes about 35 seconds. Uses almost no data."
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
    theme::heading(ui, &running.step.to_string(), theme::HEADLINE);
    let part = running.started.elapsed().as_secs_f32() / running.expected.as_secs_f32();
    // Lossy lines take longer than planned, so the bar waits just short of the end.
    ui.add(
        egui::ProgressBar::new(part.min(0.98))
            .desired_height(8.0)
            .fill(theme::TEXT),
    );
    ui.add_space(6.0);
    let cancelled = running.cancel.load(Ordering::Relaxed);
    let label = if cancelled { "Cancelling" } else { "Cancel" };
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
    compared: Option<&str>,
) -> Action {
    let mut action = Action::None;
    if report.findings.is_empty() {
        theme::heading(ui, "No measurements arrived", theme::HEADLINE);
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
            Kind::UploadBloat => Some("Set upload limits"),
            Kind::Clean if has_net_mode => Some("Open network mode"),
            _ => None,
        };
        if link.is_some_and(|text| ui.button(text).clicked()) {
            action = Action::OpenFixes;
        }
        ui.add_space(14.0);
    }

    if let Some(compared) = compared {
        theme::heading(ui, "Compared with your last test", theme::SECTION);
        ui.add(egui::Label::new(compared).wrap());
        ui.add_space(14.0);
    }

    theme::heading(ui, "Measurements", theme::SECTION);
    theme::muted(ui, &report.target);
    egui::Grid::new("measurements")
        .num_columns(6)
        .spacing([28.0, 6.0])
        .show(ui, |ui| {
            for title in [
                "Up to",
                "Typical",
                "Slowest 5%",
                "Jitter",
                "Lost",
                "Spikes caused",
            ] {
                ui.label(egui::RichText::new(title).color(theme::MUTED));
            }
            ui.end_row();
            for segment in Segment::ALL {
                ui.label(match segment {
                    Segment::Lan => "Router",
                    Segment::Isp => "ISP",
                    Segment::Remote => "Server",
                });
                match report.idle.summary(segment) {
                    Some(s) => {
                        ui.label(ms(s.median));
                        ui.label(ms(s.p95));
                        ui.label(ms(s.jitter));
                        ui.label(if report.idle.throttles_ping(segment) {
                            "ignores some pings".into()
                        } else {
                            format!("{:.1}%", s.loss_pct)
                        });
                        ui.label(report.idle.spikes(segment).to_string());
                    }
                    None => {
                        ui.label("does not answer");
                    }
                }
                ui.end_row();
            }
        });
    for (name, result) in [("download", &report.download), ("upload", &report.upload)] {
        if let Some(result) = result {
            ui.label(format!(
                "During {name} at {:.0} Mbit/s: {} to the server, {:.1}% lost",
                result.moved.mbit_per_s,
                ms(result.latency.median),
                result.latency.loss_pct
            ));
        }
    }
    for warning in &report.warnings {
        ui.add(egui::Label::new(warning).wrap());
    }

    ui.add_space(8.0);
    egui::CollapsingHeader::new("Route").show(ui, |ui| {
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
                "The server ignores ping. The last hop that answers was measured.",
            );
        }
    });
    if ui.button("Copy report").clicked() {
        ui.ctx().copy_text(report.to_string());
    }
    action
}

#[cfg(test)]
mod tests {
    use super::Outcome;

    #[test]
    fn only_tests_of_the_same_server_are_compared() {
        let outcome = |target: &str, ping, spikes| Outcome {
            target: target.into(),
            ping,
            lost: 0.0,
            spikes,
        };
        let before = outcome("a", 48.0, 6);
        assert_eq!(
            outcome("a", 31.0, 1).compare(&before).as_deref(),
            Some(
                "Ping 48 ms before, 31 ms now. Lag spikes 6 before, 1 now. Lost 0.0% before, 0.0% now."
            )
        );
        assert_eq!(outcome("b", 31.0, 1).compare(&before), None);
    }
}
