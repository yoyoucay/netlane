use std::collections::VecDeque;

use chrono::{DateTime, Duration, Local};
use eframe::egui::{self, Align, Layout, RichText};
use netlane::{
    analysis::{Analyzer, Probe, Segment, Spike, Tick, ms, times},
    error::Error,
    i18n::tr,
    monitor::{Event, spike_size},
    path::NetPath,
    report::{self, Connection},
    target::Target,
    verdict::Quality,
};

use crate::{chart, route, theme, welcome::Facts, widgets};

const KEEP: usize = 1300;
const SPIKE_LIST_WIDTH: f32 = 280.0;

#[derive(Clone, Copy)]
pub struct Sample {
    pub at: DateTime<Local>,
    pub tick: Tick,
    pub spike: Option<Spike>,
    /// Changes with every new server, so the chart does not join unrelated measurements.
    pub route: usize,
}

/// What the player wants to do next.
pub enum Go {
    Test,
    Check,
}

#[derive(Default)]
pub struct Live {
    analyzer: Analyzer,
    samples: VecDeque<Sample>,
    spikes: VecDeque<(DateTime<Local>, Spike)>,
    server: Option<(Target, NetPath)>,
    route: usize,
    totals: [usize; 3],
    notice: Option<String>,
    long_range: bool,
}

impl Live {
    pub fn stop_with(&mut self, error: &Error) {
        report::remember(error);
        self.notice = Some(error.for_player());
    }

    /// Returns the spike that the event contains, if any.
    pub fn handle(&mut self, event: Event) -> Option<Spike> {
        match event {
            Event::Path(target, path) => {
                // Figures describe the current server only. Spike counts cover the session.
                self.analyzer = Analyzer::default();
                self.server = Some((target, path));
                self.route += 1;
                self.notice = None;
            }
            Event::Tick(at, tick) => {
                let spike = self.analyzer.push(tick);
                self.samples.push_back(Sample {
                    at,
                    tick,
                    spike,
                    route: self.route,
                });
                if self.samples.len() > KEEP {
                    self.samples.pop_front();
                }
                if let Some(spike) = spike {
                    self.totals[spike.cause as usize] += 1;
                    self.spikes.push_front((at, spike));
                    self.spikes.truncate(KEEP);
                }
                return spike;
            }
            Event::Notice(error) => self.stop_with(&error),
            Event::Fatal(error) => self.stop_with(&error),
        }
        None
    }

    /// What the first screen tells about the connection. The app adds the rest.
    pub fn facts(&self) -> Facts {
        const ENOUGH: usize = 4;
        let server = self.server.as_ref();
        let summary = self
            .analyzer
            .summary(Segment::Remote)
            .filter(|_| self.analyzer.ticks() >= ENOUGH);
        Facts {
            ping: summary.map(|s| s.median),
            to_server: server.is_some_and(|(target, _)| target.is_game_server()),
            lags: self.recent_spikes().iter().any(|&count| count > 0),
            vpn: server.and_then(|(_, path)| path.vpn.clone()),
            problem: self.notice.clone(),
            ..Facts::default()
        }
    }

    /// Typical ping and lag of the last minute, for the icon beside the clock.
    pub fn at_a_glance(&self) -> (Option<f64>, [usize; 3]) {
        (self.facts().ping, self.recent_spikes())
    }

    /// The newest ping, NaN if it was lost, and whether it goes to the game's own server.
    pub fn newest_ping(&self) -> (Option<f64>, bool) {
        let ping = self
            .samples
            .back()
            .and_then(|s| match s.tick.get(Segment::Remote) {
                Probe::Ms(ms) => Some(ms),
                Probe::Lost => Some(f64::NAN),
                Probe::Absent => None,
            });
        let to_server = self
            .server
            .as_ref()
            .is_some_and(|(target, path)| target.is_game_server() && path.reached);
        (ping, to_server)
    }

    /// The same for someone who helps the player.
    pub fn connection(&self) -> Option<Connection<'_>> {
        self.server.as_ref().map(|(target, path)| Connection {
            target,
            path,
            analyzer: &self.analyzer,
            lagged: self.totals,
        })
    }

    /// Says at a glance how it goes.
    fn light(&self, recent: [usize; 3], testing: bool) -> egui::Color32 {
        match self.analyzer.summary(Segment::Remote) {
            _ if testing => theme::MUTED,
            None => theme::MUTED,
            Some(_) if recent.iter().any(|&count| count > 0) => theme::BAD,
            Some(summary) => theme::quality(Quality::of(summary.median)),
        }
    }

    /// Returns true when the user wants to go to the test.
    pub fn show(&mut self, ui: &mut egui::Ui, testing: bool, no_server_hint: &str) -> Option<Go> {
        let recent = self.recent_spikes();
        ui.horizontal(|ui| {
            widgets::pulse(ui, self.light(recent, testing));
            theme::heading(ui, &self.headline(recent, testing), theme::HEADLINE);
        });
        let detail = match (&self.notice, &self.server) {
            (Some(notice), _) => notice.clone(),
            (None, Some((target, _))) => target.to_string(),
            (None, None) => String::new(),
        };
        theme::muted(ui, detail);
        if let Some((target, _)) = &self.server
            && !testing
        {
            if target.has_no_game() {
                // The line above says already what to do.
            } else if target.waits_for_game() {
                theme::muted(ui, tr("Playing another game? Choose it at the top right."));
            } else if !target.is_game_server() {
                theme::muted(ui, no_server_hint);
            }
        }
        let vpn = self.server.as_ref().and_then(|(_, path)| path.vpn.as_ref());
        if let Some(vpn) = vpn {
            ui.add(
                egui::Label::new(tr!("{vpn} is on, so your game uses another route. This can be faster or slower. To compare, open Test and run it once with the VPN on and once with it off.", vpn = vpn))
                .wrap(),
            )
            .on_hover_text(tr("Netlane can't check your home network while the VPN is on."));
        }
        let go = (!testing).then(|| self.next_step(ui, recent)).flatten();
        ui.add_space(10.0);

        let path = self.server.as_ref().map(|(_, path)| path);
        let on_game = self
            .server
            .as_ref()
            .is_some_and(|(t, _)| t.is_game_server());
        widgets::card(ui, |ui| {
            route::show(ui, &self.analyzer, path, on_game, recent, self.totals);
        });
        ui.add_space(14.0);

        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            let chart_width = (ui.available_width() - SPIKE_LIST_WIDTH - 24.0).max(300.0);
            ui.allocate_ui_with_layout(
                egui::vec2(chart_width, height),
                Layout::top_down(Align::Min),
                |ui| self.history(ui),
            );
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(
                egui::vec2(SPIKE_LIST_WIDTH, height),
                Layout::top_down(Align::Min),
                |ui| self.spike_list(ui),
            );
        });
        go
    }

    fn next_step(&self, ui: &mut egui::Ui, recent: [usize; 3]) -> Option<Go> {
        self.analyzer.summary(Segment::Remote)?;
        let lagging = recent.iter().any(|&count| count > 0);
        let no_game = self
            .server
            .as_ref()
            .is_some_and(|(target, _)| target.waits_for_game());
        ui.horizontal(|ui| {
            let mut go = None;
            if no_game && !lagging {
                if ui.button(tr("Check my PC")).clicked() {
                    go = Some(Go::Check);
                }
                ui.label(tr("See whether your PC and connection are ready for a game."));
                return go;
            }
            let button = if lagging {
                theme::primary(tr("Find the cause"))
            } else {
                egui::Button::new(tr("Find the cause"))
            };
            if ui.add(button).clicked() {
                go = Some(Go::Test);
            }
            ui.label(if lagging && no_game {
                tr("Your connection is lagging. The test takes about 35 seconds and shows you what to do.")
            } else if lagging {
                tr("Your game is lagging. The test takes about 35 seconds and shows you what to do.")
            } else {
                tr("No lag right now. If your game lags, run this test while it happens.")
            });
            go
        })
        .inner
    }

    fn recent_spikes(&self) -> [usize; 3] {
        let since = Local::now() - Duration::minutes(1);
        let mut counts = [0; 3];
        for (_, spike) in self.spikes.iter().take_while(|(at, _)| *at >= since) {
            counts[spike.cause as usize] += 1;
        }
        counts
    }

    fn headline(&self, recent: [usize; 3], testing: bool) -> String {
        if testing {
            return tr("Waiting for the test to finish...").into();
        }
        let Some((target, path)) = &self.server else {
            return match self.notice {
                Some(_) => tr("We can't check your connection yet").into(),
                None => tr("Looking for the game server...").into(),
            };
        };
        let worst = Segment::ALL
            .into_iter()
            .max_by_key(|&s| (recent[s as usize], std::cmp::Reverse(s as usize)))
            .filter(|&s| recent[s as usize] > 0);
        match (worst, self.analyzer.summary(Segment::Remote)) {
            (Some(segment), _) => {
                let count = recent[segment as usize];
                let place = match segment {
                    Segment::Lan => tr("Lag from your home network"),
                    Segment::Isp => tr("Lag from your internet connection"),
                    Segment::Remote => tr("Lag from the game server or the route to it"),
                };
                tr!(
                    "{place}, {lagged} in the last minute",
                    place = place,
                    lagged = times(count)
                )
            }
            (None, _) if target.waits_for_game() => tr("Waiting for your game").into(),
            (None, Some(summary)) if summary.median.is_nan() => {
                tr("Your connection doesn't answer right now").into()
            }
            (None, Some(summary)) if !path.reached => {
                tr!(
                    "{state}, as far as we can check",
                    state = in_words(summary.median)
                )
            }
            (None, Some(summary)) if !target.is_game_server() => {
                tr!(
                    "{state}. Your internet answers in {ping}",
                    state = in_words(summary.median),
                    ping = ms(summary.median)
                )
            }
            (None, Some(summary)) => tr!(
                "{state}. {ping} to the game server",
                state = in_words(summary.median),
                ping = ms(summary.median)
            ),
            (None, None) => tr("Checking your connection...").into(),
        }
    }

    fn history(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            theme::heading(ui, tr("Ping"), theme::SECTION).on_hover_text(
                tr("The time the game server takes to answer. Lower is better, and below 60 ms feels good in most games."),
            );
            let newest = self.samples.back().map(|s| s.tick.get(Segment::Remote));
            match newest {
                Some(Probe::Ms(value)) => {
                    let quality = Quality::of(value);
                    theme::heading(ui, &ms(value), theme::HEADLINE);
                    ui.label(
                        RichText::new(quality.label())
                            .font(theme::strong(theme::SECTION))
                            .color(theme::quality(quality)),
                    );
                }
                Some(Probe::Lost) => {
                    theme::heading(ui, tr("no answer"), theme::HEADLINE);
                }
                Some(Probe::Absent) | None => {}
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.selectable_value(&mut self.long_range, true, tr("10 min"));
                ui.selectable_value(&mut self.long_range, false, tr("2 min"));
            });
        });
        let span = Duration::minutes(if self.long_range { 10 } else { 2 });
        chart::show(ui, &self.samples, span);
    }

    fn spike_list(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            theme::heading(ui, tr("Recent lag"), theme::SECTION);
        });
        if self.spikes.is_empty() {
            theme::muted(
                ui,
                tr("No lag so far. Keep Netlane running while you play."),
            );
            return;
        }
        let row_height = 40.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, row_height, self.spikes.len(), |ui, rows| {
                for (at, spike) in rows.filter_map(|i| self.spikes.get(i)) {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(14.0, row_height),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .add(theme::marker(spike.cause, rect.center(), 6.0));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(spike_size(*spike));
                            ui.label(
                                RichText::new(format!(
                                    "{}  {}",
                                    at.format("%H:%M:%S"),
                                    theme::name(spike.cause)
                                ))
                                .small()
                                .color(theme::MUTED),
                            );
                        });
                    });
                }
            });
    }
}

fn in_words(ping: f64) -> &'static str {
    match Quality::of(ping) {
        Quality::Good => tr("All good"),
        Quality::Slow => tr("A bit slow"),
        Quality::Bad => tr("Very slow"),
    }
}
