//! The games that are open now.

use std::time::{Duration, Instant};

use eframe::egui;
use netlane::{
    i18n::tr,
    profile::{self, Profile},
    sys,
    ui::{theme, widgets},
};

pub struct Games {
    known: Vec<Profile>,
    open: Vec<Profile>,
    /// The id, and the program for games that are not in the list.
    chosen: Option<(String, Vec<String>)>,
    looked: Instant,
}

fn mark(game: &Profile) -> (String, Vec<String>) {
    (game.id.clone(), game.processes.clone())
}

impl Games {
    pub fn new() -> Self {
        let mut this = Self {
            known: profile::load_what_works(None).0,
            open: Vec::new(),
            chosen: None,
            looked: Instant::now(),
        };
        this.refresh();
        this
    }

    pub fn look(&mut self) {
        const LOOK_EVERY: Duration = Duration::from_secs(3);
        if self.looked.elapsed() > LOOK_EVERY {
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        self.looked = Instant::now();
        let running = sys::process_names().unwrap_or_default();
        let has = |game: &Profile, exe: &str| {
            game.processes
                .iter()
                .any(|own| own.eq_ignore_ascii_case(exe))
        };
        self.open = self
            .known
            .iter()
            .filter(|game| game.is_game() && running.iter().any(|exe| has(game, exe)))
            .cloned()
            .collect();
        for program in sys::open_programs().unwrap_or_default() {
            let listed = self.known.iter().any(|game| has(game, &program.exe));
            if program.is_game
                && !listed
                && let Ok(game) = Profile::ad_hoc(&program.name, vec![program.exe])
            {
                self.open.push(game);
            }
        }
        if self.chosen().is_none() {
            self.chosen = self.open.first().map(mark);
        }
    }

    pub fn chosen(&self) -> Option<&Profile> {
        let chosen = self.chosen.as_ref()?;
        self.open.iter().find(|game| mark(game) == *chosen)
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.open.is_empty() {
            theme::muted(
                ui,
                tr(
                    "Open your game. It appears here by itself. A game that stays missing can be added in Netlane.",
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            for game in &self.open {
                let is_chosen = self.chosen.as_ref() == Some(&mark(game));
                if widgets::chip(ui, is_chosen, &game.name).clicked() {
                    self.chosen = Some(mark(game));
                }
            }
        });
    }
}
