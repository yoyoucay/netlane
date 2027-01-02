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
    analysis::{Segment, ms, times},
    diagnose::{self, DEFAULT_LOAD_URL, LoadOptions, Options, Report, Step},
    error::{Error, Result},
    i18n::tr,
    profile::Profile,
    target::Target,
    verdict::Kind,
};

use crate::{column, motion, remembered, theme, widgets};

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
    game: String,
    with_load: bool,
}

fn lag(count: usize) -> String {
    match count {
        0 => tr("no lag").into(),
        count => tr!("lagged {times}", times = times(count)),
    }
}

struct Outcome {
    game: String,
    target: String,
    to_server: bool,
    vpn: Option<String>,
    ping: f64,
    spikes: usize,
}

impl Outcome {
    fn of(game: &str, report: &Report) -> Option<Self> {
        let server = report.idle.summary(Segment::Remote)?;
        Some(Self {
            game: game.into(),
            target: report.target.clone(),
            to_server: report.to_server,
            vpn: report.path.vpn.clone(),
            ping: server.median,
            spikes: Segment::ALL
                .into_iter()
                .map(|s| report.idle.spikes(s))
                .sum(),
        })
    }

    fn compare(&self, before: &Self) -> Option<String> {
        match (&before.vpn, &self.vpn) {
            (None, Some(vpn)) => self.compare_vpn(vpn, self, before),
            (Some(vpn), None) => self.compare_vpn(vpn, before, self),
            // Two servers cannot be compared, so another target gives nothing.
            _ => (self.target == before.target).then(|| {
                tr!(
                    "Ping: {before} before, {now} now. Lag: {lag_before} before, {lag_now} now.",
                    before = ms(before.ping),
                    now = ms(self.ping),
                    lag_before = times(before.spikes),
                    lag_now = times(self.spikes)
                )
            }),
        }
    }

    /// Games often connect to another server when a VPN is switched, so the same game is enough.
    fn compare_vpn(&self, vpn: &str, with: &Self, without: &Self) -> Option<String> {
        const NOTICEABLE_MS: f64 = 5.0;
        const NOTICEABLE_LAG: usize = 2;
        if with.game != without.game || with.to_server != without.to_server {
            return None;
        }
        let better = if with.spikes.abs_diff(without.spikes) >= NOTICEABLE_LAG {
            Some(with.spikes < without.spikes)
        } else if (with.ping - without.ping).abs() >= NOTICEABLE_MS {
            Some(with.ping < without.ping)
        } else {
            None
        };
        let advice = match better {
            Some(true) => tr("Your connection is better with the VPN on."),
            Some(false) => tr("Your connection is better with the VPN off."),
            None => tr("The VPN makes no clear difference."),
        };
        Some(tr!(
            "With {vpn}: ping {ping_on}, {lag_on}. Without: ping {ping_off}, {lag_off}. {advice}",
            vpn = vpn,
            ping_on = ms(with.ping),
            lag_on = lag(with.spikes),
            ping_off = ms(without.ping),
            lag_off = lag(without.spikes),
            advice = advice
        ))
    }
}

impl Default for Test {
    fn default() -> Self {
        Self {
            state: State::Idle,
            last: None,
            compared: None,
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
                        let now = Outcome::of(&self.game, &report);
                        self.compared = self
                            .last
                            .take()
                            .zip(now.as_ref())
                            .and_then(|(before, now)| now.compare(&before));
                        self.last = now;
                        State::Done(Box::new(report))
                    }
                    Err(Error::Cancelled) => State::Idle,
                    Err(error) => State::Failed(remembered(error)),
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
                action = show_report(ui, report, has_net_mode, self.compared.as_deref());
                ui.add_space(12.0);
                if let Action::Start =
                    start_controls(ui, &mut self.with_load, tr("Start test again"))
                {
                    action = Action::Start;
                }
            }
        });
        action
    }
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
    compared: Option<&str>,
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

    if let Some(compared) = compared {
        theme::heading(ui, tr("Compared with your last test"), theme::SECTION);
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

#[cfg(test)]
mod tests {
    use super::Outcome;

    #[test]
    fn only_tests_of_the_same_server_are_compared() {
        let outcome = |target: &str, ping, spikes| Outcome {
            game: "Game".into(),
            to_server: true,
            vpn: None,
            target: target.into(),
            ping,
            spikes,
        };
        let before = outcome("a", 48.0, 6);
        assert_eq!(
            outcome("a", 31.0, 1).compare(&before).as_deref(),
            Some("Ping: 48 ms before, 31 ms now. Lag: 6 times before, 1 time now.")
        );
        assert_eq!(outcome("b", 31.0, 1).compare(&before), None);
    }

    #[test]
    fn tells_whether_the_vpn_is_worth_it() {
        let outcome = |game: &str, vpn: Option<&str>, ping, spikes| Outcome {
            game: game.into(),
            // Another server each time, as after a new connection.
            target: format!("{ping}"),
            to_server: true,
            vpn: vpn.map(Into::into),
            ping,
            spikes,
        };
        let with = |ping, spikes| outcome("a", Some("Cloudflare WARP"), ping, spikes);
        let without = |ping, spikes| outcome("a", None, ping, spikes);
        assert_eq!(
            with(14.0, 0).compare(&without(3.0, 0)).as_deref(),
            Some(
                "With Cloudflare WARP: ping 14 ms, no lag. Without: ping 3 ms, no lag. Your connection is better with the VPN off."
            )
        );
        let ends = |a: Outcome, b: Outcome, end: &str| {
            assert!(
                a.compare(&b).is_some_and(|text| text.ends_with(end)),
                "{end}"
            );
        };
        ends(without(30.0, 9), with(38.0, 1), "with the VPN on.");
        ends(without(30.0, 1), with(32.0, 0), "no clear difference.");
        assert_eq!(outcome("b", None, 3.0, 0).compare(&with(9.0, 0)), None);
    }
}
