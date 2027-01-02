//! The first screen after a start: what netlane does, what it has found, and where to go next.

use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use eframe::egui::{self, Align, Layout, RichText};
use netlane::{
    analysis::ms,
    gpu::{Heat, Snapshot},
    i18n::tr,
    session::{self, Session},
    verdict::Quality,
};

use crate::{
    motion, theme,
    widgets::{self, Step},
};

/// Long enough to be read, although most answers come faster.
const STEP: Duration = Duration::from_millis(900);
const PATIENCE: Duration = Duration::from_secs(12);
const WIDTH: f32 = 560.0;

/// What is known so far.
#[derive(Default)]
pub struct Facts {
    pub game: String,
    pub game_is_open: bool,
    /// `None` until enough answers came.
    pub ping: Option<f64>,
    pub to_server: bool,
    pub lags: bool,
    pub vpn: Option<String>,
    /// Why the connection cannot be checked.
    pub problem: Option<String>,
    pub card: Option<Snapshot>,
    pub has_servers: bool,
    /// The player has not decided about the tour yet.
    pub is_new: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Next {
    Live,
    Servers,
    Test,
    Tour,
}

pub struct Welcome {
    /// When each step began.
    began: [Option<Instant>; 3],
    results: [Option<(String, bool)>; 3],
    last: Option<Session>,
}

impl Welcome {
    pub fn new() -> Self {
        Self {
            began: [Some(Instant::now()), None, None],
            results: [None, None, None],
            // A damaged history is reported on its own page.
            last: session::load().ok().and_then(|s| s.into_iter().next()),
        }
    }

    /// Returns where to go once the player has decided.
    pub fn show(&mut self, ui: &mut egui::Ui, facts: &Facts, again: &mut bool) -> Option<Next> {
        self.work(facts);
        let mut next = None;
        let side = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
        let above = ((ui.available_height() - 430.0) / 2.0).clamp(0.0, 120.0);
        ui.add_space(above);
        ui.horizontal(|ui| {
            ui.add_space(side);
            ui.allocate_ui_with_layout(
                egui::vec2(WIDTH, ui.available_height()),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(WIDTH);
                    motion::heartbeat(ui, egui::vec2(150.0, 46.0));
                    motion::enter(ui, |ui| theme::heading(ui, greeting(), theme::WELCOME));
                    theme::muted(ui, self.introduction());
                    ui.add_space(14.0);
                    widgets::card(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        for (index, name) in [
                            tr("Looking for your game..."),
                            tr("Checking your connection..."),
                            tr("Checking your graphics card..."),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let state = match (&self.results[index], self.began[index]) {
                                (Some((text, fine)), _) => Step::Done(text, *fine),
                                (None, Some(_)) => Step::Running,
                                (None, None) => Step::Waiting,
                            };
                            widgets::step(ui, name, &state);
                        }
                    });
                    ui.add_space(14.0);
                    if self.is_done() {
                        let hot = self.results[2].as_ref().is_some_and(|(_, fine)| !fine);
                        next = decide(ui, facts, hot);
                    } else if ui.button(tr("Skip checks")).clicked() {
                        next = Some(Next::Live);
                    }
                    ui.add_space(18.0);
                    let mut hide = !*again;
                    widgets::switch(ui, &mut hide, tr("Don't show this again on next startup"));
                    *again = !hide;
                },
            );
        });
        next
    }

    fn is_done(&self) -> bool {
        self.results.iter().all(Option::is_some)
    }

    fn introduction(&self) -> String {
        match &self.last {
            None => tr("Netlane shows you why your game lags and what you can do about it.").into(),
            Some(last) => tr!(
                "Last time you played {game} for {length}. {lag}",
                game = last.game,
                length = last.length(),
                lag = last.lag_in_words()
            ),
        }
    }

    fn work(&mut self, facts: &Facts) {
        let Some(index) = self.results.iter().position(Option::is_none) else {
            return;
        };
        let began = *self.began[index].get_or_insert_with(Instant::now);
        if began.elapsed() < STEP {
            return;
        }
        let late = began.elapsed() > PATIENCE;
        self.results[index] = match index {
            0 => Some(if facts.game_is_open {
                (tr!("{game} is open", game = facts.game), true)
            } else {
                (tr("No game is open yet").into(), true)
            }),
            1 => connection(facts, late),
            _ => card(facts, late),
        };
    }
}

fn connection(facts: &Facts, late: bool) -> Option<(String, bool)> {
    if facts.ping.is_some_and(f64::is_nan) {
        // Every ping was lost.
        return Some((tr("Your connection doesn't answer right now").into(), false));
    }
    if let Some(ping) = facts.ping {
        let to = if facts.to_server {
            tr("to the game server")
        } else {
            tr("to the internet")
        };
        let quality = Quality::of(ping);
        let word = match quality {
            _ if facts.lags && facts.game_is_open => tr("Your game is lagging right now"),
            _ if facts.lags => tr("Your connection is lagging right now"),
            Quality::Good => tr("Your connection is good"),
            Quality::Slow => tr("Your connection is a bit slow"),
            Quality::Bad => tr("Your connection is very slow"),
        };
        let fine = quality == Quality::Good && !facts.lags;
        return Some((format!("{word}: {} {to}", ms(ping)), fine));
    }
    (facts.problem.is_some() || late)
        .then(|| (tr("We can't check your connection right now").into(), false))
}

fn card(facts: &Facts, late: bool) -> Option<(String, bool)> {
    let unknown = || {
        (
            tr("Your graphics card doesn't report its temperature").into(),
            true,
        )
    };
    let reading = match &facts.card {
        Some(snapshot) => snapshot.card.as_ref().ok().and_then(Option::as_ref),
        None if late => None,
        None => return None,
    };
    let known = reading.and_then(|r| r.hottest().zip(r.heat()));
    Some(known.map_or_else(unknown, |(degrees, heat)| {
        let word = match heat {
            Heat::Cool => tr("is cool"),
            Heat::Warm => tr("is warm, which is normal in games"),
            Heat::Hot => tr("is hot"),
        };
        (
            tr!(
                "Your graphics card {word}: {degrees} °C",
                word = word,
                degrees = format!("{degrees:.0}")
            ),
            heat != Heat::Hot,
        )
    }))
}

fn decide(ui: &mut egui::Ui, facts: &Facts, hot: bool) -> Option<Next> {
    let (headline, main, target) = if facts.lags {
        (
            if facts.game_is_open {
                tr("Run a test to find out why your game lags.").to_owned()
            } else {
                tr("Run a test to find the cause of the lag.").to_owned()
            },
            tr("Find the cause"),
            Next::Test,
        )
    } else if facts.game_is_open {
        (
            tr("You are ready to play.").to_owned(),
            tr("Show connection"),
            Next::Live,
        )
    } else {
        (
            tr("Start your game at any time. Netlane will detect it.").to_owned(),
            tr("Show connection"),
            Next::Live,
        )
    };
    // Whoever has lag right now wants help with that first.
    let offer_tour = facts.is_new && !facts.lags;
    let headline = if offer_tour {
        tr("New to Netlane? A short tour shows you what each page is for.").to_owned()
    } else {
        headline
    };
    ui.label(RichText::new(headline).font(theme::strong(theme::SECTION)));
    if let Some(vpn) = &facts.vpn {
        theme::muted(
            ui,
            tr!(
                "{vpn} is on. Open Test to find out whether it helps.",
                vpn = vpn
            ),
        );
    }
    if hot {
        theme::muted(ui, tr("Open PC to see how to cool your graphics card."));
    }
    ui.add_space(4.0);
    let mut next = None;
    ui.horizontal(|ui| {
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if offer_tour {
            if ui.add(theme::primary(tr("Start tour"))).clicked() || enter {
                next = Some(Next::Tour);
            }
            if ui.button(main).clicked() {
                next = Some(target);
            }
        } else if ui.add(theme::primary(main)).clicked() || enter {
            next = Some(target);
        }
        if facts.has_servers && ui.button(tr("Find nearest server")).clicked() {
            next = Some(Next::Servers);
        }
        if target != Next::Test && ui.button(tr("Find the cause of lag")).clicked() {
            next = Some(Next::Test);
        }
    });
    next
}

fn greeting() -> &'static str {
    match Local::now().hour() {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        _ => tr("Good evening"),
    }
}
