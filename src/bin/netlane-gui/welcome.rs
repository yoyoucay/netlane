//! The first screen after a start: what netlane does, what it has found, and where to go next.

use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use eframe::egui::{self, Align, Layout, RichText};
use netlane::{
    analysis::ms,
    gpu::{Heat, Snapshot},
    session::{self, Session},
    verdict::Quality,
};

use crate::{
    theme,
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
}

#[derive(Clone, Copy, PartialEq)]
pub enum Next {
    Live,
    Servers,
    Test,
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
                    theme::heading(ui, greeting(), theme::WELCOME);
                    theme::muted(ui, self.introduction());
                    ui.add_space(14.0);
                    widgets::card(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        for (index, name) in [
                            "Looking for your game",
                            "Checking your connection",
                            "Checking your graphics card",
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
                    } else if ui.button("Skip").clicked() {
                        next = Some(Next::Live);
                    }
                    ui.add_space(18.0);
                    let mut hide = !*again;
                    widgets::switch(ui, &mut hide, "Don't show this again on next startup");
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
            None => "netlane shows you why a game lags, and what you can do about it.".into(),
            Some(last) => format!(
                "Last time you played {} for {}. {}",
                last.game,
                last.length(),
                last.lag_in_words()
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
                (format!("{} is open", facts.game), true)
            } else {
                ("No game is open yet".into(), true)
            }),
            1 => connection(facts, late),
            _ => card(facts, late),
        };
    }
}

fn connection(facts: &Facts, late: bool) -> Option<(String, bool)> {
    if let Some(ping) = facts.ping {
        let to = if facts.to_server {
            "to the game server"
        } else {
            "to the internet"
        };
        let quality = Quality::of(ping);
        let word = match quality {
            _ if facts.lags => "It lags right now",
            Quality::Good => "Your connection is good",
            Quality::Slow => "Your connection is a bit slow",
            Quality::Bad => "Your connection is very slow",
        };
        let fine = quality == Quality::Good && !facts.lags;
        return Some((format!("{word}: {} {to}", ms(ping)), fine));
    }
    (facts.problem.is_some() || late)
        .then(|| ("Your connection cannot be checked right now".into(), false))
}

fn card(facts: &Facts, late: bool) -> Option<(String, bool)> {
    let unknown = || {
        (
            "Your graphics card does not tell its temperature".into(),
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
            Heat::Cool => "is cool",
            Heat::Warm => "is warm, which is normal in games",
            Heat::Hot => "is hot",
        };
        (
            format!("Your graphics card {word}: {degrees:.0} °C"),
            heat != Heat::Hot,
        )
    }))
}

fn decide(ui: &mut egui::Ui, facts: &Facts, hot: bool) -> Option<Next> {
    let (headline, main, target) = if facts.lags {
        (
            "Let us find out why it lags.".to_owned(),
            "Find the cause",
            Next::Test,
        )
    } else if facts.game_is_open {
        ("You are ready to play.".to_owned(), "Show me", Next::Live)
    } else {
        (
            "Start your game whenever you like. netlane notices it by itself.".to_owned(),
            "Continue",
            Next::Live,
        )
    };
    ui.label(RichText::new(headline).font(theme::strong(theme::SECTION)));
    if let Some(vpn) = &facts.vpn {
        theme::muted(
            ui,
            format!("{vpn} is on. The Test page tells you whether it helps."),
        );
    }
    if hot {
        theme::muted(
            ui,
            "The PC page tells you how to make your graphics card cooler.",
        );
    }
    ui.add_space(4.0);
    let mut next = None;
    ui.horizontal(|ui| {
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.add(theme::primary(main)).clicked() || enter {
            next = Some(target);
        }
        if facts.has_servers && ui.button("Find the nearest server").clicked() {
            next = Some(Next::Servers);
        }
        if target != Next::Test && ui.button("My game lags").clicked() {
            next = Some(Next::Test);
        }
    });
    next
}

fn greeting() -> &'static str {
    match Local::now().hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}
